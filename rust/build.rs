//! Compiles RE2, the parts of Abseil it needs, and the C shim into one static library.

use std::env;
use std::path::Path;

const RE2_SOURCES: &[&str] = &[
    "re2/bitmap256.cc",
    "re2/bitstate.cc",
    "re2/compile.cc",
    "re2/dfa.cc",
    "re2/filtered_re2.cc",
    "re2/mimics_pcre.cc",
    "re2/nfa.cc",
    "re2/onepass.cc",
    "re2/parse.cc",
    "re2/perl_groups.cc",
    "re2/prefilter.cc",
    "re2/prefilter_tree.cc",
    "re2/prog.cc",
    "re2/re2.cc",
    "re2/regexp.cc",
    "re2/set.cc",
    "re2/simplify.cc",
    "re2/tostring.cc",
    "re2/unicode_casefold.cc",
    "re2/unicode_groups.cc",
    "util/pcre.cc",
    "util/rune.cc",
    "util/strutil.cc",
];

const ABSL_SOURCES: &[&str] = &[
    "absl/base/internal/cycleclock.cc",
    "absl/base/internal/low_level_alloc.cc",
    "absl/base/internal/raw_logging.cc",
    "absl/base/internal/spinlock.cc",
    "absl/base/internal/spinlock_wait.cc",
    "absl/base/internal/strerror.cc",
    "absl/base/internal/sysinfo.cc",
    "absl/base/internal/thread_identity.cc",
    "absl/base/throw_delegate.cc",
    "absl/base/internal/unscaledcycleclock.cc",
    "absl/container/internal/hashtablez_sampler.cc",
    "absl/container/internal/hashtablez_sampler_force_weak_definition.cc",
    "absl/container/internal/raw_hash_set.cc",
    "absl/debugging/internal/decode_rust_punycode.cc",
    "absl/debugging/internal/demangle.cc",
    "absl/debugging/internal/demangle_rust.cc",
    "absl/debugging/internal/address_is_readable.cc",
    "absl/debugging/internal/elf_mem_image.cc",
    "absl/debugging/internal/examine_stack.cc",
    "absl/debugging/internal/utf8_for_code_point.cc",
    "absl/debugging/internal/vdso_support.cc",
    "absl/debugging/stacktrace.cc",
    "absl/debugging/symbolize.cc",
    "absl/flags/commandlineflag.cc",
    "absl/flags/internal/commandlineflag.cc",
    "absl/flags/internal/flag.cc",
    "absl/flags/internal/private_handle_accessor.cc",
    "absl/flags/internal/program_name.cc",
    "absl/flags/marshalling.cc",
    "absl/flags/reflection.cc",
    "absl/flags/usage_config.cc",
    "absl/hash/internal/city.cc",
    "absl/hash/internal/hash.cc",
    "absl/log/internal/globals.cc",
    "absl/log/internal/log_format.cc",
    "absl/log/internal/log_message.cc",
    "absl/log/internal/log_sink_set.cc",
    "absl/log/internal/nullguard.cc",
    "absl/log/internal/proto.cc",
    "absl/log/internal/structured_proto.cc",
    "absl/log/globals.cc",
    "absl/log/log_sink.cc",
    "absl/numeric/int128.cc",
    "absl/strings/ascii.cc",
    "absl/strings/charconv.cc",
    "absl/strings/internal/charconv_bigint.cc",
    "absl/strings/internal/charconv_parse.cc",
    "absl/strings/internal/memutil.cc",
    "absl/strings/internal/str_format/arg.cc",
    "absl/strings/internal/str_format/bind.cc",
    "absl/strings/internal/str_format/extension.cc",
    "absl/strings/internal/str_format/float_conversion.cc",
    "absl/strings/internal/str_format/output.cc",
    "absl/strings/internal/str_format/parser.cc",
    "absl/strings/internal/utf8.cc",
    "absl/strings/match.cc",
    "absl/strings/numbers.cc",
    "absl/strings/str_cat.cc",
    "absl/strings/str_split.cc",
    "absl/synchronization/internal/create_thread_identity.cc",
    "absl/synchronization/internal/graphcycles.cc",
    "absl/synchronization/internal/futex_waiter.cc",
    "absl/synchronization/internal/kernel_timeout.cc",
    "absl/synchronization/internal/per_thread_sem.cc",
    "absl/synchronization/internal/pthread_waiter.cc",
    "absl/synchronization/internal/waiter_base.cc",
    "absl/synchronization/mutex.cc",
    "absl/time/clock.cc",
    "absl/time/duration.cc",
    "absl/time/internal/cctz/src/time_zone_fixed.cc",
    "absl/time/internal/cctz/src/time_zone_if.cc",
    "absl/time/internal/cctz/src/time_zone_impl.cc",
    "absl/time/internal/cctz/src/time_zone_info.cc",
    "absl/time/internal/cctz/src/time_zone_libc.cc",
    "absl/time/internal/cctz/src/time_zone_lookup.cc",
    "absl/time/internal/cctz/src/time_zone_posix.cc",
    "absl/time/internal/cctz/src/zone_info_source.cc",
    "absl/time/time.cc",
];

const ABSL_WINDOWS_SOURCES: &[&str] = &[
    "absl/synchronization/internal/win32_waiter.cc",
    "absl/time/internal/cctz/src/time_zone_name_win.cc",
];

fn main() {
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let re2 = Path::new("vendor/re2");
    let absl = Path::new("vendor/abseil-cpp");

    assert!(
        re2.join("re2/re2.h").exists() && absl.join("absl").exists(),
        "vendored sources are missing: run `git submodule update --init`"
    );

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++20")
        .include(re2)
        .include(absl)
        .define("NDEBUG", None)
        .define("NOMINMAX", None)
        // the addon's speed depends on RE2, so optimize it in debug builds too
        .opt_level(3)
        .warnings(false)
        .flag_if_supported("-fvisibility=hidden")
        .flag_if_supported("-fvisibility-inlines-hidden")
        .flag_if_supported("/EHsc")
        .file("csrc/shim.cc")
        .files(RE2_SOURCES.iter().map(|file| re2.join(file)))
        .files(ABSL_SOURCES.iter().map(|file| absl.join(file)));

    match os.as_str() {
        "windows" => {
            build.files(ABSL_WINDOWS_SOURCES.iter().map(|file| absl.join(file)));
            println!("cargo:rustc-link-lib=advapi32");
            println!("cargo:rustc-link-lib=dbghelp");
        }
        "macos" => {
            build.flag("-mmacosx-version-min=10.15");
            println!("cargo:rustc-link-lib=framework=CoreFoundation");
        }
        "wasi" => {
            napi_build::setup();
            let sdk = env::var("WASI_SDK_PATH").expect("WASI_SDK_PATH must be set");
            let libraries = format!("{sdk}/share/wasi-sysroot/lib/wasm32-wasip1");
            println!("cargo:rustc-link-search={libraries}");
            println!("cargo:rustc-link-search={libraries}/noeh");
            println!("cargo:rustc-link-lib=static=c++abi");
            build.flag("-fno-exceptions");
            build.flag("-msimd128"); // also in .cargo/config.toml
            build.file("csrc/memchr.cc");
            // Abseil refers to these, but RE2 does not need them
            for feature in ["signal", "mman", "process-clocks", "getpid"] {
                let name = feature.to_uppercase().replace('-', "_");
                build.define(&format!("_WASI_EMULATED_{name}"), None);
                println!("cargo:rustc-link-lib=wasi-emulated-{feature}");
            }
        }
        _ => {
            build.flag_if_supported("-pthread");
        }
    }

    build.compile("re2_shim");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=vendor/re2/re2");
}
