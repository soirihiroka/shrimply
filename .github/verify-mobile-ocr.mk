.PHONY: verify-mobile-ocr
verify-mobile-ocr: appkit-ffmpeg
	$(APPKIT_BUILD_ENV) $(CARGO) test --locked -p shrimply-preview-interaction-nori touch_long_press_and_both_ocr_handles
