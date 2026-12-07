.PHONY: verify-crash-dumps
verify-crash-dumps: appkit-ffmpeg
	$(APPKIT_BUILD_ENV) $(CARGO) test --locked -p shrimply-cross-ui-core crash_dump_preserves_native_exception_and_skips_success_and_cancellation
