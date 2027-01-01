use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

fn verify_sha256(path: &Path, expected_hash: &str) -> Result<bool, io::Error> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let hash_bytes = hasher.finalize();
    let calculated_hash = hex::encode(hash_bytes);
    Ok(calculated_hash == expected_hash)
}

fn download_and_verify(
    url: &str,
    dest_path: &Path,
    expected_hash: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let temp_filename = dest_path.file_name().unwrap();
    let temp_path = out_dir.join(temp_filename);

    println!(
        "cargo:warning=Downloading to temporary path: {:?}",
        temp_path
    );
    let mut response = reqwest::blocking::get(url)?;

    if !response.status().is_success() {
        let status = response.status();
        let error_body = response
            .text()
            .unwrap_or_else(|_| "Could not read error body".to_string());
        return Err(format!("Download failed with status {}: {}", status, error_body).into());
    }

    let mut temp_file = fs::File::create(&temp_path)?;
    response.copy_to(&mut temp_file)?;
    println!("cargo:warning=Download complete. Verifying file integrity...");

    match verify_sha256(&temp_path, expected_hash) {
        Ok(true) => {
            fs::copy(&temp_path, dest_path)?;
            fs::remove_file(&temp_path)?;
            println!(
                "cargo:warning=Successfully downloaded and verified {:?}.",
                dest_path
            );
            Ok(())
        }
        Ok(false) => {
            fs::remove_file(&temp_path)?;
            Err("Verification failed! The downloaded file is corrupt.".into())
        }
        Err(e) => {
            fs::remove_file(&temp_path).ok();
            Err(format!("Could not verify file after download: {}", e).into())
        }
    }
}

/// A library of ONNX Runtime that ships with the app.
struct OnnxLibrary {
    download: &'static str,
    name: &'static str,
    sha256: &'static str,
}

impl OnnxLibrary {
    /// Puts the library in `dest_dir`, downloading it unless the right one is there.
    fn provide(&self, dest_dir: &Path) {
        let dest_path = dest_dir.join(self.name);
        if dest_path.exists() {
            match verify_sha256(&dest_path, self.sha256) {
                Ok(true) => {
                    println!(
                        "cargo:warning={} already exists and is valid. Skipping download.",
                        self.name
                    );
                    return;
                }
                Ok(false) => {
                    println!(
                        "cargo:warning=File {:?} exists but has incorrect hash. Deleting and re-downloading.",
                        dest_path
                    );
                    fs::remove_file(&dest_path).unwrap();
                }
                Err(e) => {
                    println!(
                        "cargo:warning=Could not verify file {:?}: {}. Re-downloading.",
                        dest_path, e
                    );
                }
            }
        }

        let download_url = format!(
            "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/onnxruntimes-v1.24.4/{}?download=true",
            self.download
        );
        println!("cargo:warning=Downloading {}", download_url);
        if let Err(e) = download_and_verify(&download_url, &dest_path, self.sha256) {
            panic!("Failed to download and verify {}: {}", self.name, e);
        }
    }
}

fn validate_macos_library(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let install_name_output = Command::new("otool").arg("-D").arg(path).output()?;
    if !install_name_output.status.success() {
        return Err(format!(
            "otool could not inspect ONNX Runtime: {}",
            String::from_utf8_lossy(&install_name_output.stderr)
        )
        .into());
    }

    let install_names = String::from_utf8(install_name_output.stdout)?;
    let install_name = install_names
        .lines()
        .nth(1)
        .map(str::trim)
        .ok_or("ONNX Runtime does not have a Mach-O install name")?;

    if !install_name.starts_with("@rpath/libonnxruntime") || !install_name.ends_with(".dylib") {
        return Err(format!("ONNX Runtime has a non-portable install name: {install_name}").into());
    }

    let dependencies = Command::new("otool").arg("-L").arg(path).output()?;
    if !dependencies.status.success() {
        return Err("otool could not inspect ONNX Runtime dependencies".into());
    }
    let dependencies = String::from_utf8(dependencies.stdout)?;
    if dependencies.contains("/opt/homebrew/") || dependencies.contains("/usr/local/") {
        return Err("ONNX Runtime contains a build-machine dependency path".into());
    }

    Ok(())
}

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());

    // Apple Silicon and Linux use 1.25.1, the first with the WebGPU plugin AI Object Removal
    // needs. The Windows files are the DirectML builds (1.24.4), which load DirectML.dll only when
    // asked for it, so they run on the CPU without it. 1.23.2 is the last version for Intel Macs.
    let libraries: &[OnnxLibrary] = match (target_os.as_str(), target_arch.as_str()) {
        ("windows", "x86_64") => &[OnnxLibrary {
            download: "onnxruntime-directml-windows-x86_64.dll",
            name: "onnxruntime.dll",
            sha256: "e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40",
        }],
        ("windows", "aarch64") => &[OnnxLibrary {
            download: "onnxruntime-directml-windows-aarch64.dll",
            name: "onnxruntime.dll",
            sha256: "939fa0be435d253eadd9e394ee94ad6b6ac1878c83b64118bb4bda669eb0e28c",
        }],
        ("linux", "x86_64") => &[
            OnnxLibrary {
                download: "libonnxruntime-1.25.1-linux-x86_64.so",
                name: "libonnxruntime.so",
                sha256: "7a7c63fec274e9577477a0158a03a205e3ed9320b032a2df2b2a01b6ae1d3b94",
            },
            OnnxLibrary {
                download: "libonnxruntime-providers-webgpu-linux-x86_64.so",
                name: "libonnxruntime_providers_webgpu.so",
                sha256: "5b711b9dcececc2d08ffb33d3847df4c7d24804c2d1ff93aa26d2d11891c9916",
            },
        ],
        ("linux", "aarch64") => &[
            OnnxLibrary {
                download: "libonnxruntime-1.25.1-linux-aarch64.so",
                name: "libonnxruntime.so",
                sha256: "e34095ad2791f1f05ed17324ede7873b4fdb4c136b3ba3f1dd5093d2e76d4192",
            },
            OnnxLibrary {
                download: "libonnxruntime-providers-webgpu-linux-aarch64.so",
                name: "libonnxruntime_providers_webgpu.so",
                sha256: "f883094e682f385177cc1ff536005166d18dea8647daeb3d4ae0d030f0fce659",
            },
        ],
        ("macos", "x86_64") => &[OnnxLibrary {
            download: "libonnxruntime-macos-x86_64.dylib",
            name: "libonnxruntime.dylib",
            sha256: "8c9c78de65ea3786f987c0d980e9c1b13a3a5fbc6b3e2965ba05b450e6e4c054",
        }],
        ("macos", "aarch64") => &[
            OnnxLibrary {
                download: "libonnxruntime-1.25.1-macos-aarch64.dylib",
                name: "libonnxruntime.dylib",
                sha256: "8fb965cb044a02621f3f2980df40ca583e3e15f0bdbac0fa9e89b3300ef8a670",
            },
            OnnxLibrary {
                download: "libonnxruntime-providers-webgpu-macos-aarch64.dylib",
                name: "libonnxruntime_providers_webgpu.dylib",
                sha256: "5a52ebaa356ccee1e3ce115793466839571ea906b4b37cbc68aef579f4464792",
            },
        ],
        ("android", "aarch64") => &[OnnxLibrary {
            download: "libonnxruntime-android-arm64-v8a.so",
            name: "libonnxruntime.so",
            sha256: "7f2f5c400f70a70bc4dce907752c48e2691de5e70d4c08cff45639e0e98f480e",
        }],
        _ => panic!("Unsupported target: {}-{}", target_os, target_arch),
    };

    let dest_dir = if target_os == "android" {
        manifest_dir.join("libs").join("arm64-v8a")
    } else {
        manifest_dir.join("resources")
    };

    fs::create_dir_all(&dest_dir).unwrap();
    for library in libraries {
        library.provide(&dest_dir);
        if target_os == "macos" {
            validate_macos_library(&dest_dir.join(library.name))
                .unwrap_or_else(|e| panic!("Failed to validate {} for macOS: {e}", library.name));
        }
    }

    if target_os == "android" {
        let jni_libs_dir = manifest_dir.join("gen/android/app/src/main/jniLibs/arm64-v8a");
        fs::create_dir_all(&jni_libs_dir).unwrap();
        for library in libraries {
            fs::copy(dest_dir.join(library.name), jni_libs_dir.join(library.name)).unwrap();
        }

        println!("cargo:rustc-env=ORT_LIB_LOCATION={}", dest_dir.display());
        println!("cargo:rustc-env=ORT_STRATEGY=manual");
        println!("cargo:rustc-link-search=native={}", dest_dir.display());
    }

    println!("cargo:rerun-if-changed=build.rs");

    tauri_build::build()
}
