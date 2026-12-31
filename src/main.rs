#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
mod tienda;
fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    native::main();
}
