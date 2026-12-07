.PHONY: verify-ocr-item-gate
verify-ocr-item-gate: appkit-ffmpeg
	$(APPKIT_BUILD_ENV) $(CARGO) test --locked -p shrimply-preview-interaction-nori item_selection_gates_ocr_interaction_without_restarting_recognition
