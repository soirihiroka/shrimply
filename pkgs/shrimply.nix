{
  alsa-lib,
  boost,
  clang,
  cmake,
  cudaPackages,
  expat,
  ffmpeg,
  fontconfig,
  freetype,
  gcc,
  gnumake,
  gobject-introspection,
  gtk4,
  gtksourceview5,
  harfbuzzFull,
  icu,
  lib,
  libadwaita,
  libglvnd,
  libjpeg,
  libpng,
  libwebp,
  libx11,
  lld,
  llvmPackages,
  makeShellWrapper,
  ninja,
  nv-codec-headers-12,
  openssl,
  pipewire,
  pkg-config,
  poppler_gi,
  python3,
  rhubarbSrc,
  rustPlatform,
  shrimply-slang,
  shrimply-oidn,
  spirv-tools,
  src,
  uv,
  vulkan-headers,
  vulkan-loader,
  vte-gtk4,
  wrapGAppsHook4,
  zlib,
}:
let
  cudaStubs = lib.getOutput "stubs" cudaPackages.cuda_cudart;
  cudaToolkit = cudaPackages.cudatoolkit;
in
rustPlatform.buildRustPackage {
  pname = "shrimply";
  version = (builtins.fromTOML (builtins.readFile ../Cargo.toml)).workspace.package.version;

  inherit src;
  SHRIMPLY_BUILD_GIT_HASH = src.rev or src.dirtyRev or "";
  SHRIMPLY_BUILD_SOURCE_TIME = toString (src.lastModified or "");
  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    clang
    cmake
    gcc
    gnumake
    gobject-introspection
    lld
    ninja
    pkg-config
    python3
    spirv-tools
    (wrapGAppsHook4.override { makeWrapper = makeShellWrapper; })
  ];

  buildInputs = [
    cudaToolkit
    alsa-lib
    boost
    expat
    ffmpeg
    fontconfig
    freetype
    gtk4
    gtksourceview5
    harfbuzzFull
    icu
    libadwaita
    libglvnd
    libjpeg
    libpng
    libwebp
    libx11
    nv-codec-headers-12
    openssl
    pipewire
    poppler_gi
    shrimply-slang
    vulkan-headers
    vulkan-loader
    vte-gtk4
    zlib
  ];

  CARGO = "cargo";
  RUSTC = "rustc";
  CUDA_HOME = cudaToolkit;
  CUDA_HOST_CXX = "g++";
  CUDA_TOOLKIT_PATH = cudaToolkit;
  CLANGCC = "${clang}/bin/clang";
  CLANGCXX = "${clang}/bin/clang++";
  SHRIMPLY_FFMPEG_PREFIX = ffmpeg;
  LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
  NIX_LDFLAGS = "-L${cudaStubs}/lib/stubs -L${shrimply-slang}/lib";
  PKG_CONFIG = "pkg-config";
  SLANG_INCLUDE_DIR = "${shrimply-slang}/include";
  SLANG_LIBRARY_DIR = "${shrimply-slang}/lib";

  buildPhase = ''
    runHook preBuild
    export OPTIX_ROOT="$PWD/external/optix-dev"
    export SHRIMPLY_POCKETSPHINX_CACHE="$PWD/.pocketsphinx-cache"
    mkdir "$SHRIMPLY_POCKETSPHINX_CACHE"
    cp ${rhubarbSrc}/rhubarb/lib/cmusphinx-en-us-5.2/{mdef,means,variances,mixture_weights,transition_matrices,feature_transform} \
      "$SHRIMPLY_POCKETSPHINX_CACHE/"
    cp ${rhubarbSrc}/rhubarb/lib/pocketsphinx-rev13216/model/en-us/en-us-phone.lm.bin \
      "$SHRIMPLY_POCKETSPHINX_CACHE/phone_lm"
    make release
    runHook postBuild
  '';

  # The application tests require CUDA hardware, display services, and test fixtures.
  doCheck = false;

  installPhase = ''
    runHook preInstall

    install -Dm755 target/release/shrimply "$out/bin/shrimply"
    install -Dm644 vendor/pocketsphinx/LICENSE \
      "$out/share/licenses/shrimply/PocketSphinx-code.txt"
    install -Dm644 vendor/pocketsphinx/MODEL-LICENSE \
      "$out/share/licenses/shrimply/PocketSphinx-model.txt"
    install -Dm644 vendor/rhubarb-lip-sync/LICENSE \
      "$out/share/licenses/shrimply/Rhubarb-Lip-Sync.txt"
    install -Dm644 vendor/vision/LICENSE \
      "$out/share/licenses/shrimply/OpenCV-Vision.txt"
    install -Dm644 vendor/rubberband/COPYING \
      "$out/share/licenses/shrimply/Rubber-Band.txt"
    install -Dm644 crates/panko/crates/panko-media/LICENSE-FunDSP \
      "$out/share/licenses/shrimply/FunDSP.txt"
    install -m644 crates/ika/crates/ika-icons/catalogs/*-LICENSE "$out/share/licenses/shrimply/"

    install -Dm644 assets/icons/dev.shrimply.Shrimply.svg \
      "$out/share/icons/hicolor/scalable/apps/dev.shrimply.Shrimply.svg"
    install -Dm644 assets/icons/dev.shrimply.Shrimply-project.svg \
      "$out/share/icons/hicolor/scalable/mimetypes/dev.shrimply.Shrimply-project.svg"
    install -Dm644 assets/dev.shrimply.Shrimply-mime.xml \
      "$out/share/mime/packages/dev.shrimply.Shrimply-mime.xml"
    sed -e "s|^Exec=.*|Exec=$out/bin/shrimply %f|" \
      -e "s|^TryExec=.*|TryExec=$out/bin/shrimply|" \
      assets/dev.shrimply.Shrimply.desktop \
      > dev.shrimply.Shrimply.desktop
    install -Dm644 dev.shrimply.Shrimply.desktop \
      "$out/share/applications/dev.shrimply.Shrimply.desktop"

    sh packaging/linux/install-manim-worker.sh "$out"

    runHook postInstall
  '';

  preFixup = ''
    gappsWrapperArgs+=(
      --inherit-argv0
      --prefix PATH : ${
        lib.makeBinPath [
          ffmpeg
          uv
        ]
      }
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ ffmpeg gcc.cc.lib zlib libglvnd vulkan-loader shrimply-oidn ]}:/run/opengl-driver/lib
      --run 'export UV_PROJECT_ENVIRONMENT="''${UV_PROJECT_ENVIRONMENT:-''${XDG_CACHE_HOME:-$HOME/.cache}/shrimply/manim}"'
    )
  '';

  meta = {
    description = "Free and open-source video editor";
    homepage = "https://github.com/soirihiroka/shrimply";
    license = lib.licenses.gpl3Plus;
    mainProgram = "shrimply";
    platforms = [ "x86_64-linux" ];
  };
}
