// SPDX-License-Identifier: MIT

fn main() -> Result<(), Box<dyn std::error::Error>> {
    shrimply_codec_worker::run(&["r3d", "r3d-cuda"])
}
