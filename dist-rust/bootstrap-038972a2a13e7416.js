import init, * as bindings from '/fnav-rust-web-d442b11ea93e9542.js';

window.wasmBindings = bindings;

let wasm;
try {

    wasm = await init({ module_or_path: '/fnav-rust-web-e7e6d05d619e0cbe_bg.wasm' });
} catch (error) {
    dispatchEvent(new CustomEvent("TrunkApplicationStartupFailed", {detail: {error}}));
    throw error;
}


dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));
