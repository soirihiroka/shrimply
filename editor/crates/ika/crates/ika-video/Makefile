REPO_ROOT := $(abspath ../../../../..)
FFMPEG := $(REPO_ROOT)/external/ffmpeg
LIBCODEC_WEB := $(REPO_ROOT)/vendor/libcodec/shrimply-video-codec/src/web.c
AV1 := $(REPO_ROOT)/vendor/libcodec/shrimply-decode/av1
AV1_SOURCES := $(AV1)/split.c $(AV1)/grain.c
BUILD ?= $(REPO_ROOT)/target/ika-video-wasm
OUTPUT ?= $(BUILD)/pkg
EMCC ?= emcc
BUN ?= bun
ZLIB_FLAGS := -sUSE_ZLIB=1
FFMPEG_INPUTS := $(FFMPEG)/configure $(FFMPEG)/RELEASE
ARCHIVES := libavformat/libavformat.a libavcodec/libavcodec.a libswscale/libswscale.a libavutil/libavutil.a

JOBS ?= $(shell getconf _NPROCESSORS_ONLN)

# Keep the player-only worker free of export codecs.
ifeq ($(EDITOR_EXPORT),1)
OPTIMIZATIONS := --enable-small --disable-asm --disable-inline-asm
PREFIX := $(BUILD)/prefix
MODULE := ika-encode
REQUIRED := $(addsuffix _ENCODER,LIBX264 LIBX265 LIBVPX_VP8 LIBVPX_VP9 LIBAOM_AV1 PRORES_KS PNG APNG GIF FFV1 QTRLE MOVTEXT AAC FLAC PCM_S16LE LIBOPUS LIBVORBIS LIBMP3LAME)
RUNTIME := -sENVIRONMENT=web,worker -sMAXIMUM_MEMORY=1073741824 -sSTACK_SIZE=2097152
FFMPEG_INPUTS += $(BUILD)/encoders
export PKG_CONFIG_LIBDIR := $(PREFIX)/lib/pkgconfig
FLAGS := --enable-muxer=webm,mp4,mov,matroska,avi,gif,apng,flac,wav,ogg,mp3 \
  --enable-gpl --enable-libx264 --enable-libx265 --enable-libvpx --enable-libaom \
  --enable-libopus --enable-libmp3lame --enable-libvorbis --pkg-config-flags=--static \
  --enable-encoder=libx264,libx265,libvpx_vp8,libvpx_vp9,libaom_av1,prores_ks,png,apng,gif,ffv1,qtrle,movtext \
  --enable-encoder=aac,flac,pcm_s16le,libopus,libvorbis,libmp3lame \
  --enable-avfilter --enable-swresample --enable-filter=atempo,abuffer,abuffersink,aformat,aresample \
  --extra-cflags=-I$(PREFIX)/include --extra-ldflags=-L$(PREFIX)/lib --extra-libs=-sDEFAULT_TO_CXX=1
LIBS := -L$(PREFIX)/lib -lx264 -lx265 -lvpx -laom -lopus -lvorbisenc -lvorbis -logg -lmp3lame -sDEFAULT_TO_CXX=1
ARCHIVES := libavfilter/libavfilter.a libswresample/libswresample.a $(ARCHIVES)
SOURCES := $(addprefix $(dir $(LIBCODEC_WEB)),web_mux.c web_tempo.c)
else
# Keep size tuning in the offline encoder. The decoder runs on playback deadlines.
OPTIMIZATIONS := --enable-simd128 --disable-debug
MODULE := ika-ffmpeg
REQUIRED := APNG_DECODER
RUNTIME := -sENVIRONMENT=worker -sMAXIMUM_MEMORY=268435456 -sASYNCIFY=1 -sASYNCIFY_STACK_SIZE=65536
SOURCES := $(LIBCODEC_WEB) $(AV1_SOURCES)
FLAGS := --enable-demuxer=mov,matroska,avi,mpegts,mpegps,flv,ogg,asf,ivf,gif,apng,mxf,nut,dv \
		--enable-decoder=h264,hevc,vp8,vp9,av1,ffv1,prores,apng,gif,png,mpeg1video,mpeg2video,mpeg4,theora,dvvideo,mjpeg,wmv1,wmv2,wmv3,vc1,huffyuv,lagarith,utvideo,dnxhd,cfhd,rawvideo \
		--enable-parser=h264,hevc,vp8,vp9,av1,mpegvideo,mpeg4video,mjpeg,vc1
endif

.DELETE_ON_ERROR:
.PHONY: web
web: $(OUTPUT)/$(MODULE).js
ifneq ($(EDITOR_EXPORT),1)
web: $(OUTPUT)/ika-video-worker.js
endif

.PHONY: check-encoders
$(BUILD)/encoders: $(REPO_ROOT)/packaging/nori-web-codecs.py check-encoders
	uv run --no-project --python 3.13 python "$<" "$(BUILD)" "$(JOBS)"

$(BUILD)/configured: $(FFMPEG_INPUTS) Makefile
	mkdir -p "$(BUILD)"
	cd "$(BUILD)" && "$(FFMPEG)/configure" \
		--arch=wasm32 --target-os=none --enable-cross-compile --cc="$(EMCC)" \
		--ar=emar --ranlib=emranlib --nm=emnm $(OPTIMIZATIONS) \
		--disable-everything --disable-autodetect --disable-programs --disable-doc \
		--disable-avfilter --disable-avdevice --disable-swresample \
		--disable-pthreads --disable-network --disable-runtime-cpudetect --enable-zlib \
		$(FLAGS) \
		--extra-cflags="-msimd128 $(ZLIB_FLAGS)" --extra-ldflags="$(ZLIB_FLAGS)"
	for feature in $(REQUIRED); do grep -qx "#define CONFIG_$${feature} 1" "$(BUILD)/config_components.h" || exit 1; done
	touch "$@"

$(BUILD)/archives: $(BUILD)/configured
	$(MAKE) -j$(JOBS) -C "$(BUILD)" $(ARCHIVES)
	touch "$@"

$(OUTPUT)/$(MODULE).js: $(SOURCES) Makefile $(BUILD)/archives
	mkdir -p "$(OUTPUT)"
	$(EMCC) -O3 -msimd128 $(ZLIB_FLAGS) -I"$(BUILD)" -I"$(FFMPEG)" -I"$(FFMPEG)/libavcodec" \
		-DHAVE_AV_CONFIG_H -DBUILDING_avcodec $(SOURCES) \
		$(addprefix $(BUILD)/,$(ARCHIVES)) $(LIBS) -sMODULARIZE=1 -sEXPORT_ES6=1 \
		$(RUNTIME) -sALLOW_MEMORY_GROWTH=1 \
		-sEXPORTED_RUNTIME_METHODS=ccall,UTF8ToString,HEAPU8 -sEXPORTED_FUNCTIONS=_malloc,_free \
		-o "$@"

$(OUTPUT)/ika-video-worker.js: web/worker.ts $(dir $(LIBCODEC_WEB))webcodecs.ts
	mkdir -p "$(OUTPUT)"
	$(BUN) build web/worker.ts --target browser --format esm --outfile "$@"
