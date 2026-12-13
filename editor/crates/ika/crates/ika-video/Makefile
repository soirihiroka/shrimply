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

# Nori muxes browser-encoded packets. Keep the player-only worker small.
ifeq ($(WEBM_EXPORT),1)
WEBM_FLAGS := --enable-muxer=webm --enable-avfilter --enable-swresample --enable-filter=atempo,abuffer,abuffersink,aformat,aresample
ARCHIVES := libavfilter/libavfilter.a libswresample/libswresample.a $(ARCHIVES)
WEBM_ENV := web,
WEBM_SOURCE := $(addprefix $(dir $(LIBCODEC_WEB)),web_mux.c web_tempo.c)
endif

.DELETE_ON_ERROR:
.PHONY: web
web: $(OUTPUT)/ika-video-worker.js $(OUTPUT)/ika-ffmpeg.js

$(BUILD)/configured: $(FFMPEG_INPUTS) Makefile
	mkdir -p "$(BUILD)"
	cd "$(BUILD)" && "$(FFMPEG)/configure" \
		--arch=wasm32 --target-os=none --enable-cross-compile --cc="$(EMCC)" \
		--ar=emar --ranlib=emranlib --nm=emnm --disable-asm --disable-inline-asm \
		--disable-everything --disable-autodetect --disable-programs --disable-doc \
		--disable-avfilter --disable-avdevice --disable-swresample \
		--disable-pthreads --disable-network --disable-runtime-cpudetect --enable-zlib \
		--enable-small $(WEBM_FLAGS) --enable-demuxer=mov,matroska,avi,mpegts,mpegps,flv,ogg,asf,ivf,gif,apng,mxf,nut,dv \
		--enable-decoder=h264,hevc,vp8,vp9,av1,ffv1,prores,apng,gif,png,mpeg1video,mpeg2video,mpeg4,theora,dvvideo,mjpeg,wmv1,wmv2,wmv3,vc1,huffyuv,lagarith,utvideo,dnxhd,cfhd,rawvideo \
		--enable-parser=h264,hevc,vp8,vp9,av1,mpegvideo,mpeg4video,mjpeg,vc1 \
		--extra-cflags="-msimd128 $(ZLIB_FLAGS)" --extra-ldflags="$(ZLIB_FLAGS)"
	grep -qx '#define CONFIG_APNG_DECODER 1' "$(BUILD)/config_components.h"
	touch "$@"

$(BUILD)/archives: $(BUILD)/configured
	$(MAKE) -C "$(BUILD)" $(ARCHIVES)
	touch "$@"

$(OUTPUT)/ika-ffmpeg.js: $(LIBCODEC_WEB) $(WEBM_SOURCE) $(AV1_SOURCES) Makefile $(BUILD)/archives
	mkdir -p "$(OUTPUT)"
	$(EMCC) -O3 -msimd128 $(ZLIB_FLAGS) -I"$(BUILD)" -I"$(FFMPEG)" -I"$(FFMPEG)/libavcodec" \
		-DHAVE_AV_CONFIG_H -DBUILDING_avcodec "$(LIBCODEC_WEB)" $(WEBM_SOURCE) $(AV1_SOURCES) \
		$(addprefix $(BUILD)/,$(ARCHIVES)) -sMODULARIZE=1 -sEXPORT_ES6=1 \
		-sENVIRONMENT=$(WEBM_ENV)worker -sASYNCIFY=1 -sASYNCIFY_STACK_SIZE=65536 \
		-sALLOW_MEMORY_GROWTH=1 -sMAXIMUM_MEMORY=268435456 \
		-sEXPORTED_RUNTIME_METHODS=ccall,UTF8ToString,HEAPU8 -sEXPORTED_FUNCTIONS=_malloc,_free \
		-o "$@"

$(OUTPUT)/ika-video-worker.js: web/worker.ts
	mkdir -p "$(OUTPUT)"
	$(BUN) build web/worker.ts --target browser --format esm --outfile "$@"
