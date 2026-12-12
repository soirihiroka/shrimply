# Same dav1d dependency as packaging/linux-ffmpeg.py, built for each ABI.
DAV1D := $(OUT)/dav1d-1.5.5
$(DAV1D)/meson.build:
	mkdir -p $(OUT)
	cd $(OUT) && curl -fLsS https://download.videolan.org/pub/videolan/dav1d/1.5.5/dav1d-1.5.5.tar.xz -o dav1d-1.5.5.tar.xz
	cd $(OUT) && echo 'ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e  dav1d-1.5.5.tar.xz' | sha256sum -c - && tar -xf dav1d-1.5.5.tar.xz

$(OUT)/threaded-fast/dav1d/src/libdav1d.a: DAV_FLAGS := --cross-file $(DAV1D)/package/crossfiles/wasm32.meson -Dc_args="-pthread -msimd128" -Dc_link_args=-pthread
$(OUT)/%/dav1d/src/libdav1d.a: $(DAV1D)/meson.build
	meson setup $(@D)/.. $(DAV1D) --default-library=static --buildtype=release -Denable_tools=false -Denable_tests=false -Dbitdepths=8 $(DAV_FLAGS)
	ninja -j4 -C $(@D)/.. src/libdav1d.a

# Link ahead of libdav1d.a to select the 8-bit WebAssembly DSP functions.
$(OUT)/threaded-fast/simd.o: av1/simd.c $(OUT)/threaded-fast/dav1d/src/libdav1d.a
	emcc -O3 -DNDEBUG -DBITDEPTH=8 -msimd128 -pthread -I$(@D)/dav1d -I$(@D)/dav1d/include -I$(DAV1D) -I$(DAV1D)/include -c $< -o $@

AV1_SPLIT := $(addprefix $(OUT)/threaded-fast/,split.o cbs.o cbs_av1.o)
$(AV1_SPLIT) &: av1/split.c $(addprefix $(FF)/libavcodec/,av1dec.c cbs.c cbs_av1.c cbs_av1_syntax_template.c) $(OUT)/threaded-fast/config.h
	cd $(OUT)/threaded-fast && emcc -O3 -msimd128 -pthread -fPIC $(INCLUDES) -DCBS_AV1=1 -DHAVE_AV_CONFIG_H -DBUILDING_avcodec -c $(CURDIR)/av1/split.c $(FF)/libavcodec/cbs.c $(FF)/libavcodec/cbs_av1.c
$(WEB)/front.js: $(AV1_SPLIT)
