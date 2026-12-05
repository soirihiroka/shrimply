import errno
import json
import os
from pathlib import Path
import pty
import select
import subprocess
import tempfile
import time

ebi = Path("crates/ebi/target/debug/ebi").resolve()

def run(args, source="", cwd=None):
    return subprocess.run([ebi, *args], input=source, text=True, capture_output=True, cwd=cwd)

result = run(["run", "-"], "let price = 12\nprice + 1\nprice * 3\n")
assert result.returncode == 0 and result.stdout == "36\n", result
result = run(["run", "-", "--json"], "return 2 + 5\n")
assert result.returncode == 0 and json.loads(result.stdout)["result"]["text"] == "7", result
result = run(["run", "-"], "let price = 12\n")
assert result.returncode == 0 and result.stdout == "()\n", result
result = run(["run", "-"], "unknown_name\n")
assert result.returncode == 1 and "unknown_name" in result.stderr, result
with tempfile.TemporaryDirectory() as directory:
    base = Path(directory)
    (base / "helpers.ebi").write_text("fn twice(value: Number): Number {\n    return value * 2\n}\n")
    (base / "main.ebi").write_text('import "helpers.ebi" as helpers\nhelpers.twice(21)\n')
    result = run(["run", base / "main.ebi"])
    assert result.returncode == 0 and result.stdout == "42\n", result
    (base / "-").write_text("7 + 11\n")
    literal_dash = run(["run", "./-"], cwd=base)
    assert literal_dash.returncode == 0 and literal_dash.stdout == "18\n", literal_dash
    result = run(["run", "-"], (base / "main.ebi").read_text(), cwd=base)
    assert result.returncode == 0 and result.stdout == "42\n", result

result = run(["repl"], "let base = 10\nbase + 2\n# previous result stays silent\nno_such_value\nfn triple(value: Number): Number {\nreturn value * 3\n}\ntriple(base)\n.reset\n1+2\n.exit\n")
assert result.returncode == 1 and result.stdout == "12\n30\n3\n", result
assert "no_such_value" in result.stderr, result

result = run(["repl"], "mut amount = 1\namount = amount + 2\namount\namount = unknown_name\namount\n")
assert result.returncode == 1 and result.stdout == "3\n3\n", result

master, slave = pty.openpty()
env = os.environ | {"TERM": "xterm-256color"}
with subprocess.Popen([ebi, "repl"], stdin=slave, stdout=slave, stderr=slave, env=env) as child:
    os.close(slave)
    try:
        def expect(value):
            output = bytearray()
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                if select.select([master], [], [], 0.1)[0]:
                    try:
                        output += os.read(master, 4096)
                    except OSError as error:
                        if error.errno == errno.EIO:
                            break
                        raise
                    if value in output:
                        return output
            raise AssertionError((value, bytes(output)))

        expect(b"> ")
        os.write(master, b"let subtotal = 15\r")
        expect(b"\r\n")
        os.write(master, b"subtot\t")
        expect(b"> subtotal")
        os.write(master, b" * 2\r")
        expect(b"\r\n30\r\n")
        os.write(master, b"\x1b[A")
        expect(b"> subtotal * 2")
        os.write(master, b"\x03")
        expect(b"^C")
        os.write(master, b"fn triple(value: Number): Number {\r")
        expect(b"... ")
        os.write(master, b"return value * 3\r")
        expect(b"... ")
        os.write(master, b"}\r")
        expect(b"> ")
        os.write(master, b"trip\t")
        expect(b"> triple")
        os.write(master, b"(subtotal)\r")
        expect(b"\r\n45\r\n")
        os.write(master, b"\x04")
        assert child.wait(8) == 0
    finally:
        os.close(master)
        if child.poll() is None:
            child.kill()
print("Ebi file, stdin, diagnostics, multiline functions, state, Tab, history and terminal controls passed")

counter = run(["run", "-"], """
let original = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(original, ["red", "green", "orange"])
assert(Counter.count(original, "red") == 2)
assert(Counter.count(updated, "red") == 1)
assert(Counter.count(updated, "orange") == -1)
assert(Counter.count(updated, "none") == 0)
assert(Counter.total(updated) == 3)
assert(Counter.elements(updated).len() == 4)
assert(Counter.most_common(updated, 2).get(0).unwrap({key="?", count=0}).key == "blue")
assert(Counter.count(Counter("ååb"), "å") == 2)
assert(Counter.total(Counter.update(Counter(), {"negative": -3, "positive": 5})) == 2)
Counter.total(original)
""")
assert counter.returncode == 0 and counter.stdout == "6\n", counter
maps = run(["run", "-"], """
let base = {"theme": "light", "base": 3}
let config = base.with_key("theme", "dark").without_key("base")
let maps = [base].appendleft(config)
assert(decode<String>(base["theme"]) == "light")
assert(decode<String>(ChainMap.get(maps, "theme").unwrap(Data("other"))) == "dark")
assert(decode<Number>(ChainMap.flatten(maps)["base"]) == 3)
let first = OrderedDict.set(OrderedDict(), "z", 3)
let second = OrderedDict.set(first, "a", 4)
assert(first.keys.len() == 1)
assert(second.keys.get(0).unwrap("?") == "z")
assert(OrderedDict.move_to_end(second, "z").keys.get(0).unwrap("?") == "a")
assert(OrderedDict.remove(second, "a").keys.len() == 1)
assert(decode<Number>(OrderedDict.get(second, "a").unwrap(Data(0))) == 4)
maps.popleft().len()
""")
assert maps.returncode == 0 and maps.stdout == "1\n", maps
overflow = run(["run", "-"], 'Counter.elements(Counter({"x": 1000000000}))')
assert overflow.returncode == 1 and "list limit" in overflow.stderr, overflow
print("Counter, immutable edits, ordered maps, layered maps, and allocation limits passed")

sorting = run(["run", "-"], """
fn magnitude(value: Number): Number {
    return abs(value)
}
let values = [3, 1, 2]
assert(values.sort().get(0).unwrap(0) == 1)
assert(values.sort(reverse=true).get(0).unwrap(0) == 3)
assert(values.reverse().get(0).unwrap(0) == 2)
assert(values.get(0).unwrap(0) == 3)
let ranked = [-3, -1, 2].sort(key=magnitude)
ranked.get(0).unwrap(0)
""")
assert sorting.returncode == 0 and sorting.stdout == "-1\n", sorting
print("Ascending, descending, reverse-order, and key-function sorting passed")

import itertools
import struct

# Use the host's Python slicing directly as the reference for bounds and steps.
for items in [[], [0, 1, 2, 3, 4]]:
    checks = [f"let items: List<Number, {len(items)}> = {items}"]
    bounds = [None, -80, -5, -1, 0, 2, 5, 80]
    steps = [None, -9223372036854775808, -3, -1, 1, 2, 9223372036854775808]
    for start, stop, step in itertools.product(bounds, bounds, steps):
        spelling = lambda value: "" if value is None else str(value)
        index = f"{spelling(start)}:{spelling(stop)}"
        if step is not None:
            index += f":{step}"
        expected = items[slice(start, stop, step)]
        access = f"items[{index}]"
        checks.append(f"assert({access} == {expected})" if expected else f"assert({access}.len() == 0)")
    checks += ["items.len()"]
    result = run(["run", "-"], "\n".join(checks))
    assert result.returncode == 0 and result.stdout == f"{len(items)}\n", result

result = run(["run", "-"], """
let source = [1, 2, 3, 4]
let head: List<Number, 2> = source[:2]
let reversed: List<Number, 4> = source[::-1]
assert(head == [1,2])
assert(reversed == [4,3,2,1])
assert(source.slice(start=-2,step=-1) == [3,2,1])
source[1]
""")
assert result.returncode == 0 and result.stdout == "2\n", result
for expression in ("items[::0]", "items[::step]", "items[1.5:]"):
    result = run(["run", "-"], "let items = [1, 2, 3]\nlet step = 0\n" + expression)
    assert result.returncode == 1 and ("nonzero" in result.stderr or "integer" in result.stderr), result
formatted = run(["fmt", "-"], "let values=[1, 2, 3]\nvalues[ : : -1 ]\n")
assert formatted.returncode == 0 and "values[::-1]" in formatted.stdout, formatted

with tempfile.TemporaryDirectory() as directory:
    base = Path(directory)
    for name, shape, values in [
        ("matrix", (3, 2), (0, 1, 2, 3, 4, 5)),
        ("empty_rows", (0, 2), ()),
        ("empty_columns", (3, 0), ()),
    ]:
        header = f"{{'descr': '<i4', 'fortran_order': False, 'shape': {shape}, }}"
        header += " " * ((-11 - len(header)) % 64) + "\n"
        data = struct.pack("<" + "i" * len(values), *values)
        (base / f"{name}.npy").write_bytes(b"\x93NUMPY\x01\x00" + struct.pack("<H", len(header)) + header.encode() + data)
    result = run(["run", "-"], """
let matrix = read<Array<Number>>("matrix.npy")
let empty_rows = read<Array<Number>>("empty_rows.npy")
let empty_columns = read<Array<Number>>("empty_columns.npy")
assert(matrix[1:].shape == [2,2])
assert(matrix[::-2].shape == [2,2])
assert(matrix[::-2].get(2).unwrap(-1) == 0)
assert(matrix[1:].get(0).unwrap(-1) == 2)
assert(matrix.shape == [3,2])
assert(matrix.slice(end=1).shape == [1,2])
assert(empty_rows[::-1].shape == [0,2])
assert(empty_columns[::2].shape == [2,0])
matrix[::-1].get(0).unwrap(-1)
""", cwd=base)
    assert result.returncode == 0 and result.stdout == "4\n", result

print("Python slice differential cases, exact lengths, formatting, errors, and shaped arrays passed")
