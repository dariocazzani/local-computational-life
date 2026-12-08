/* tslint:disable */
/* eslint-disable */

/**
 * Web entry point: eframe drives us from the canvas element in index.html.
 */
export function wasm_start(): void;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly wasm_start: () => void;
    readonly main: (a: number, b: number) => number;
    readonly wasm_bindgen_d912b2cc255506e5___convert__closures_____invoke___wasm_bindgen_d912b2cc255506e5___JsValue__core_6a51abefd5362b2___result__Result_____wasm_bindgen_d912b2cc255506e5___JsError___true_: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen_d912b2cc255506e5___convert__closures_____invoke___core_6a51abefd5362b2___result__Result_____wasm_bindgen_d912b2cc255506e5___JsValue___true_: (a: number, b: number) => [number, number];
    readonly wasm_bindgen_d912b2cc255506e5___convert__closures_____invoke___js_sys_fec12e1b45a36952___Array______true_: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_d912b2cc255506e5___convert__closures_____invoke___js_sys_fec12e1b45a36952___Array______true__3: (a: number, b: number, c: any) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __wbindgen_destroy_closure: (a: number, b: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
