import init, * as bindings from '/fnav-rust-web-352a742b262cc608.js';

window.wasmBindings = bindings;

let wasm;
try {

    wasm = await init({ module_or_path: '/fnav-rust-web-a7faad88fbe3f42c_bg.wasm' });
} catch (error) {
    dispatchEvent(new CustomEvent("TrunkApplicationStartupFailed", {detail: {error}}));
    throw error;
}


dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));
