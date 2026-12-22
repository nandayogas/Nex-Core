Letakkan libnex_core.so di folder ini.

File ini dihasilkan dari project Rust nex-core, dengan perintah
(dijalankan di dalam folder nex-core, butuh Android NDK):

    rustup target add aarch64-linux-android
    cargo install cargo-ndk
    cargo ndk -t arm64-v8a -o ../nex-android/app/src/main/jniLibs build --release

Hasilnya akan berada di: app/src/main/jniLibs/arm64-v8a/libnex_core.so
