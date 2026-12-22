import init, * as bindings from '/fnav-rust-web-5ec1d9c36e697edd.js';

window.wasmBindings = bindings;

let wasm;
try {

    wasm = await init({ module_or_path: '/fnav-rust-web-5e91a5c82e875ab7_bg.wasm' });
} catch (error) {
    dispatchEvent(new CustomEvent("TrunkApplicationStartupFailed", {detail: {error}}));
    throw error;
}


dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));
