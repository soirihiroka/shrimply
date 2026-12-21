export interface Scene {
  readonly name: string;
  readonly frames: number;
}

export interface Target {
  readonly scene: string;
  /** Zero-based frame within the selected scene. */
  readonly frame: number;
}

export interface SeekContext extends Target {
  /** Scene time in seconds. */
  readonly time: number;
  readonly fps: number;
  /** Viewport dimensions in CSS pixels. */
  readonly width: number;
  readonly height: number;
}

export type Seek = (context: SeekContext) => void | Promise<void>;

export type ClientOptions = {
  fps?: number;
  seek?: Seek;
} & ({duration: number; scenes?: never} | {scenes: readonly Scene[]; duration?: never});

export function install(options: ClientOptions): void;

export interface Bridge {
  readonly version: 1;
  readonly fps: number;
  readonly scenes: readonly Scene[];
  seek(target: Target): Promise<void>;
}

declare global {
  interface Window {
    shrimply?: Bridge;
    shrimplyReady?: Promise<void>;
  }
}
