import type {Plugin} from 'vite';
export type {Bridge, ClientOptions, Scene, Seek, SeekContext, Target} from './client.mjs';

export type Options =
  | {
      /** Animation length in seconds. */
      duration: number;
      fps?: number;
      /** Project-relative path to a module with a default Seek export. */
      entry?: string;
      motionCanvas?: never;
    }
  | {
      /** Project-relative path to the Motion Canvas project. */
      motionCanvas: string;
      duration?: never;
      fps?: never;
      entry?: never;
    };

export default function shrimply(options: Options): Plugin;
