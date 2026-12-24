import init, * as bindings from '/fnav-rust-web-ecc1919c1c09797f.js';

window.wasmBindings = bindings;

let wasm;
try {

    wasm = await init({ module_or_path: '/fnav-rust-web-1b8011fc435f2a85_bg.wasm' });
} catch (error) {
    dispatchEvent(new CustomEvent("TrunkApplicationStartupFailed", {detail: {error}}));
    throw error;
}


dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));
