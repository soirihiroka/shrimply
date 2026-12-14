{
  alsa-lib,
  boost,
  clang,
  cmake,
  ffmpeg,
  freetype,
  gcc,
  gnumake,
  lib,
  libglvnd,
  lld,
  llvmPackages,
  mkShell,
  ninja,
  nv-codec-headers-12,
  openssl,
  pango,
  pkg-config,
  pipewire,
  poppler_gi,
  python3,
  ripgrep,
  rustToolchain,
  shrimply-slang,
  shrimply-oidn,
  spirv-tools,
  uv,
  vulkan-headers,
  vulkan-loader,
  zlib,
}:
mkShell {
  packages = [
    rustToolchain
    alsa-lib
    boost
    clang
    cmake
    ffmpeg
    freetype
    gcc
    gnumake
    libglvnd
    lld
    ninja
    nv-codec-headers-12
    openssl
    pango
    pkg-config
    pipewire
    poppler_gi
    python3
    ripgrep
    shrimply-slang
    spirv-tools
    uv
    vulkan-headers
    vulkan-loader
  ];

  CARGO = "cargo";
  RUSTC = "rustc";
  SHRIMPLY_FFMPEG_PREFIX = ffmpeg;
  LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
  NIX_CC_USE_RESPONSE_FILE = "1";
  NIX_LDFLAGS = "-L${shrimply-slang}/lib";
  PKG_CONFIG = "pkg-config";
  SLANG_INCLUDE_DIR = "${shrimply-slang}/include";
  SLANG_LIBRARY_DIR = "${shrimply-slang}/lib";

  shellHook = ''
    export NIX_CFLAGS_COMPILE=
    export NIX_LDFLAGS="-L${shrimply-slang}/lib"
    export LD_LIBRARY_PATH="${
      lib.makeLibraryPath ([
        gcc.cc.lib
        zlib
        shrimply-slang
        shrimply-oidn
        libglvnd
        vulkan-loader
      ])
    }:/run/opengl-driver/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  '';
}
