{
  alsa-lib,
  boost,
  clang,
  cmake,
  cudaPackages,
  ffmpeg,
  freetype,
  gcc,
  gnumake,
  gn,
  gobject-introspection,
  gtk4,
  gtksourceview5,
  lib,
  libadwaita,
  libglvnd,
  lld,
  llvmPackages,
  mkShell,
  ninja,
  nv-codec-headers-12,
  openssl,
  pkg-config,
  pipewire,
  poppler_gi,
  python3,
  qt6,
  ripgrep,
  rustToolchain,
  shrimply-slang,
  shrimply-oidn,
  spirv-tools,
  uv,
  vte-gtk4,
  vulkan-headers,
  vulkan-loader,
  withQt ? true,
  zlib,
}:
let
  cudaStubs = lib.getOutput "stubs" cudaPackages.cuda_cudart;
  cudaToolkit = cudaPackages.cudatoolkit;
  qtEnv = qt6.env "shrimply-qt" [
    qt6.qtbase
    qt6.qtdeclarative
    qt6.qtwayland
  ];
  qtPackages = lib.optional withQt qtEnv;
in
mkShell {
  packages = [
    rustToolchain
    cudaToolkit
    alsa-lib
    boost
    clang
    cmake
    ffmpeg
    freetype
    gcc
    gnumake
    gn
    gobject-introspection
    gtk4
    gtksourceview5
    libadwaita
    libglvnd
    lld
    ninja
    nv-codec-headers-12
    openssl
    pkg-config
    pipewire
    poppler_gi
    python3
    ripgrep
    shrimply-slang
    spirv-tools
    uv
    vte-gtk4
    vulkan-headers
    vulkan-loader
  ] ++ qtPackages;

  CARGO = "cargo";
  RUSTC = "rustc";
  CUDA_HOME = cudaToolkit;
  CUDA_HOST_CXX = "g++";
  CUDA_TOOLKIT_PATH = cudaToolkit;
  SHRIMPLY_FFMPEG_PREFIX = ffmpeg;
  LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
  NIX_CC_USE_RESPONSE_FILE = "1";
  NIX_LDFLAGS = "-L${cudaStubs}/lib/stubs -L${shrimply-slang}/lib";
  PKG_CONFIG = "pkg-config";
  QT_QMAKE = lib.optionalString withQt "${qtEnv}/bin/qmake";
  SLANG_INCLUDE_DIR = "${shrimply-slang}/include";
  SLANG_LIBRARY_DIR = "${shrimply-slang}/lib";
  SKIA_GN_COMMAND = "${gn}/bin/gn";

  shellHook = ''
    export NIX_CFLAGS_COMPILE=
    export NIX_LDFLAGS="-L${cudaStubs}/lib/stubs -L${shrimply-slang}/lib"
    export LD_LIBRARY_PATH="${
      lib.makeLibraryPath ([
        gcc.cc.lib
        zlib
        shrimply-slang
        shrimply-oidn
        libglvnd
        vulkan-loader
      ] ++ qtPackages)
    }:/run/opengl-driver/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  '';
}
