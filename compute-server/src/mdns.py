import ipaddress
import logging
import socket
import struct
import threading
import uuid

try:
    import fcntl
except ImportError:  # pragma: no cover - non-POSIX platforms
    fcntl = None

logger = logging.getLogger("shrimply.mdns")

MDNS_ADDR = "224.0.0.251"
MDNS_PORT = 5353
SERVICE_TYPE = "_shrimply-compute._tcp.local."
META_SERVICE = "_services._dns-sd._udp.local."

TYPE_A = 1
TYPE_PTR = 12
TYPE_TXT = 16
TYPE_SRV = 33
TYPE_ANY = 255

CLASS_IN = 1
CLASS_FLUSH = 0x8001
QU_BIT = 0x8000
DEFAULT_TTL = 120
SIOCGIFADDR = 0x8915


def _is_loopback_host(host: str) -> bool:
    stripped = host.strip().strip("[]").lower()
    if stripped == "localhost":
        return True
    try:
        return ipaddress.ip_address(stripped).is_loopback
    except ValueError:
        return False


def _is_usable_ipv4(raw: str) -> bool:
    try:
        addr = ipaddress.IPv4Address(raw)
    except ValueError:
        return False
    return not (addr.is_loopback or addr.is_unspecified or addr.is_multicast)


def _local_ipv4_addresses(host: str) -> list[str]:
    stripped = host.strip()
    try:
        explicit = ipaddress.IPv4Address(stripped)
        if _is_usable_ipv4(str(explicit)):
            return [str(explicit)]
    except ValueError:
        pass

    found: list[str] = []

    def _add(ip: str) -> None:
        if _is_usable_ipv4(ip) and ip not in found:
            found.append(ip)

    if fcntl is not None and hasattr(socket, "if_nameindex"):
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
                for _, ifname in socket.if_nameindex():
                    try:
                        req = struct.pack("256s", ifname.encode("utf-8")[:15])
                        res = fcntl.ioctl(probe.fileno(), SIOCGIFADDR, req)
                        _add(socket.inet_ntoa(res[20:24]))
                    except OSError:
                        continue
        except OSError:
            pass

    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
            probe.connect(("192.0.2.1", 80))
            _add(probe.getsockname()[0])
    except OSError:
        pass

    try:
        for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET):
            sockaddr = info[4]
            if isinstance(sockaddr[0], str):
                _add(sockaddr[0])
    except OSError:
        pass

    return found


def _encode_name(name: str) -> bytes:
    out = bytearray()
    for label in name.rstrip(".").split("."):
        if not label:
            continue
        encoded = label.encode("utf-8")[:63]
        out.append(len(encoded))
        out.extend(encoded)
    out.append(0)
    return bytes(out)


def _decode_name(packet: bytes, offset: int) -> tuple[str, int] | None:
    labels: list[str] = []
    pos = offset
    next_offset: int | None = None
    visited: set[int] = set()
    while pos < len(packet):
        if pos in visited:
            return None
        visited.add(pos)
        length = packet[pos]
        if length == 0:
            if next_offset is None:
                next_offset = pos + 1
            return (".".join(labels) + "." if labels else ".", next_offset)
        if (length & 0xC0) == 0xC0:
            if pos + 1 >= len(packet):
                return None
            pointer = ((length & 0x3F) << 8) | packet[pos + 1]
            if next_offset is None:
                next_offset = pos + 2
            pos = pointer
            continue
        if (length & 0xC0) != 0:
            return None
        end = pos + 1 + length
        if end > len(packet):
            return None
        labels.append(packet[pos + 1 : end].decode("utf-8", errors="replace"))
        pos = end
    return None


def _parse_questions(packet: bytes) -> tuple[int, list[tuple[str, int, int]]] | None:
    if len(packet) < 12:
        return None
    tx_id, flags, qdcount, _, _, _ = struct.unpack("!HHHHHH", packet[:12])
    if (flags & 0x8000) != 0 or qdcount == 0:
        return None
    offset = 12
    questions: list[tuple[str, int, int]] = []
    for _ in range(qdcount):
        decoded = _decode_name(packet, offset)
        if decoded is None:
            return None
        name, offset = decoded
        if offset + 4 > len(packet):
            return None
        qtype, qclass = struct.unpack("!HH", packet[offset : offset + 4])
        offset += 4
        questions.append((name.lower(), qtype, qclass))
    return tx_id, questions


def _build_rr(name: str, rtype: int, rclass: int, ttl: int, rdata: bytes) -> bytes:
    return _encode_name(name) + struct.pack("!HHIH", rtype, rclass, ttl, len(rdata)) + rdata


def _build_txt(entries: list[str]) -> bytes:
    out = bytearray()
    for entry in entries:
        raw = entry.encode("utf-8")[:255]
        out.append(len(raw))
        out.extend(raw)
    return bytes(out) if out else b"\x00"


def _build_response(tx_id: int, answers: list[bytes], additionals: list[bytes]) -> bytes:
    header = struct.pack("!HHHHHH", tx_id, 0x8400, 0, len(answers), 0, len(additionals))
    return header + b"".join(answers) + b"".join(additionals)


def _display_name() -> str:
    raw = socket.gethostname().split(".")[0].strip()
    cleaned = "".join(ch for ch in raw if ch >= " " and ch != "\x7f")
    return cleaned[:240] or "Shrimply Compute Server"


class MdnsAdvertiser:
    def __init__(self, port: int, addresses: list[str]) -> None:
        self._port = port
        self._addresses = addresses
        instance_id = f"shrimply-{uuid.uuid4().hex}"
        self._instance_fqdn = f"{instance_id}.{SERVICE_TYPE}"
        self._host_fqdn = f"{instance_id}.local."
        self._name = _display_name()
        self._stop = threading.Event()
        self._sock = self._open_socket(addresses)
        self._thread = threading.Thread(target=self._serve, name="shrimply-mdns", daemon=True)

    @staticmethod
    def _open_socket(addresses: list[str]) -> socket.socket:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM, socket.IPPROTO_UDP)
        try:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            if hasattr(socket, "SO_REUSEPORT"):
                try:
                    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
                except OSError:
                    pass
            sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 255)
            sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_LOOP, 1)
            sock.bind(("", MDNS_PORT))
            mcast = socket.inet_aton(MDNS_ADDR)
            joined = False
            for ip in addresses:
                try:
                    sock.setsockopt(
                        socket.IPPROTO_IP,
                        socket.IP_ADD_MEMBERSHIP,
                        struct.pack("=4s4s", mcast, socket.inet_aton(ip)),
                    )
                    joined = True
                except OSError:
                    continue
            if not joined:
                sock.setsockopt(
                    socket.IPPROTO_IP,
                    socket.IP_ADD_MEMBERSHIP,
                    struct.pack("=4s4s", mcast, socket.inet_aton("0.0.0.0")),
                )
            sock.settimeout(0.5)
        except OSError:
            sock.close()
            raise
        return sock

    def _ptr_record(self, ttl: int) -> bytes:
        return _build_rr(SERVICE_TYPE, TYPE_PTR, CLASS_IN, ttl, _encode_name(self._instance_fqdn))

    def _meta_ptr_record(self, ttl: int) -> bytes:
        return _build_rr(META_SERVICE, TYPE_PTR, CLASS_IN, ttl, _encode_name(SERVICE_TYPE))

    def _srv_record(self, ttl: int) -> bytes:
        rdata = struct.pack("!HHH", 0, 0, self._port) + _encode_name(self._host_fqdn)
        return _build_rr(self._instance_fqdn, TYPE_SRV, CLASS_FLUSH, ttl, rdata)

    def _txt_record(self, ttl: int) -> bytes:
        return _build_rr(self._instance_fqdn, TYPE_TXT, CLASS_FLUSH, ttl, _build_txt([f"name={self._name}"]))

    def _a_records(self, ttl: int) -> list[bytes]:
        return [
            _build_rr(self._host_fqdn, TYPE_A, CLASS_FLUSH, ttl, socket.inet_aton(ip))
            for ip in self._addresses
        ]

    def _all_records(self, ttl: int) -> list[bytes]:
        return [self._ptr_record(ttl), self._srv_record(ttl), self._txt_record(ttl), *self._a_records(ttl)]

    def _send(self, packet: bytes, destination: tuple[str, int] = (MDNS_ADDR, MDNS_PORT)) -> None:
        try:
            self._sock.sendto(packet, destination)
        except OSError as exc:
            logger.debug("mDNS send failed: %s", exc)

    def _handle_query(self, packet: bytes, addr: tuple[str, int]) -> None:
        parsed = _parse_questions(packet)
        if parsed is None:
            return
        tx_id, questions = parsed
        answers: list[bytes] = []
        additionals: list[bytes] = []
        unicast = False

        def _append_unique(target: list[bytes], records: list[bytes]) -> None:
            for record in records:
                if record not in target:
                    target.append(record)

        for qname, qtype, qclass in questions:
            if (qclass & 0x7FFF) not in (CLASS_IN, 255):
                continue
            if qname == SERVICE_TYPE and qtype in (TYPE_PTR, TYPE_ANY):
                _append_unique(answers, [self._ptr_record(DEFAULT_TTL)])
                _append_unique(
                    additionals,
                    [self._srv_record(DEFAULT_TTL), self._txt_record(DEFAULT_TTL), *self._a_records(DEFAULT_TTL)],
                )
                unicast = unicast or bool(qclass & QU_BIT)
            elif qname == META_SERVICE and qtype in (TYPE_PTR, TYPE_ANY):
                _append_unique(answers, [self._meta_ptr_record(DEFAULT_TTL)])
                unicast = unicast or bool(qclass & QU_BIT)
            elif qname == self._instance_fqdn and qtype in (TYPE_SRV, TYPE_TXT, TYPE_ANY):
                if qtype in (TYPE_SRV, TYPE_ANY):
                    _append_unique(answers, [self._srv_record(DEFAULT_TTL)])
                if qtype in (TYPE_TXT, TYPE_ANY):
                    _append_unique(answers, [self._txt_record(DEFAULT_TTL)])
                _append_unique(additionals, self._a_records(DEFAULT_TTL))
                unicast = unicast or bool(qclass & QU_BIT)
            elif qname == self._host_fqdn and qtype in (TYPE_A, TYPE_ANY):
                _append_unique(answers, self._a_records(DEFAULT_TTL))
                unicast = unicast or bool(qclass & QU_BIT)

        if not answers:
            return
        additionals = [rec for rec in additionals if rec not in answers]
        legacy_unicast = addr[1] != MDNS_PORT
        resp_id = tx_id if legacy_unicast else 0
        response = _build_response(resp_id, answers, additionals)
        destination = addr if (unicast or legacy_unicast) else (MDNS_ADDR, MDNS_PORT)
        self._send(response, destination)

    def _serve(self) -> None:
        announcement = _build_response(0, self._all_records(DEFAULT_TTL), [])
        self._send(announcement)
        if not self._stop.wait(0.25):
            self._send(announcement)
        while not self._stop.is_set():
            try:
                data, addr = self._sock.recvfrom(4096)
            except TimeoutError:
                continue
            except OSError:
                break
            self._handle_query(data, addr)

    def start(self) -> None:
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        self._thread.join(timeout=2.0)
        self._send(_build_response(0, self._all_records(0), []))
        try:
            self._sock.close()
        except OSError:
            pass


def start_advertiser(host: str, port: int) -> MdnsAdvertiser | None:
    if _is_loopback_host(host):
        return None
    addresses = _local_ipv4_addresses(host)
    if not addresses:
        logger.warning("Skipping mDNS advertisement: no non-loopback IPv4 interface found")
        return None
    try:
        advertiser = MdnsAdvertiser(port, addresses)
        advertiser.start()
        logger.info("Advertising compute server via mDNS (%s) on %s:%d", SERVICE_TYPE, ", ".join(addresses), port)
        return advertiser
    except OSError as exc:
        logger.warning("Could not start mDNS advertiser: %s", exc)
        return None
