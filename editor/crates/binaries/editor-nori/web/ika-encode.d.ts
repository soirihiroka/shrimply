type Channel = Float32Array<ArrayBuffer>;
export interface Codec {
  HEAPU8: Uint8Array;
  ccall(name: string, result: "number", types: string[], args: (string | number)[]): number;
  UTF8ToString(pointer: number): string;
  _malloc(length: number): number;
  _free(pointer: number): void;
  _ika_mux_error(code: number): number;
  _ika_mux_packet(
    index: number,
    ptr: number,
    length: number,
    start: number,
    duration: number,
    key: number,
    dts: number,
  ): number;
  _ika_mux_picture(ptr: number, frame: number): number;
  _ika_mux_samples(ptr: number, length: number, cursor: number): number;
  _ika_mux_finish(): number;
  _ika_tempo_process(filter: number, count: number): number;
  _ika_tempo_close(filter: number): void;
  ikaPosition: number;
  ikaWrite: (data: Uint8Array<ArrayBuffer>) => void;
  ikaReadAudio?: (left: Channel, right: Channel) => void;
  ikaWriteAudio?: (left: Channel, right: Channel) => void;
}
export default function load(): Promise<Codec>;
