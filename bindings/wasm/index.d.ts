export declare const DIFF_DELETE: -1;
export declare const DIFF_EQUAL: 0;
export declare const DIFF_INSERT: 1;

export type DiffOp = -1 | 0 | 1;
export type DiffTuple = [DiffOp, string];

export interface DiffCallOptions {
  jsProfile?: boolean;
}

export interface ApplyResult {
  text: string;
  applied: boolean[];
}

export interface DiffloomWasm {
  diff(oldText: string, newText: string, options?: DiffCallOptions): DiffTuple[];
  diffUtf16(oldText: string, newText: string): DiffTuple[];
  matchMain(text: string, pattern: string, location?: number): number;
  patchMake(oldText: string, newText: string): string;
  patchApply(patchText: string, inputText: string): ApplyResult;
}

export declare function loadDiffloom(
  wasmBytesOrPath?: Uint8Array | ArrayBuffer | string
): Promise<DiffloomWasm>;
