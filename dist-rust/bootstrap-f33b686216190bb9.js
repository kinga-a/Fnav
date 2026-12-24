import init, * as bindings from '/fnav-rust-web-77fd72f2714bc2f2.js';

window.wasmBindings = bindings;

let wasm;
try {

    wasm = await init({ module_or_path: '/fnav-rust-web-7bb2980882dbd257_bg.wasm' });
} catch (error) {
    dispatchEvent(new CustomEvent("TrunkApplicationStartupFailed", {detail: {error}}));
    throw error;
}


dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));
