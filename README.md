<p align="center">
  <img src="assets/icons/dev.shrimply.Shrimply.svg" alt="Shrimply logo" width="128">
  <p align="center">
      <a href="https://trendshift.io/repositories/197189?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-197189" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/trendshift/repositories/197189/daily?language=Rust" alt="soirihiroka%2Fshrimply | Trendshift" width="250" height="55"/></a>
  </p>

</p>


# Shrimply

**you're telling me a shrimp made this video?! Σ( ﾟдﾟ)**

<img width="1150" height="791" alt="image" src="https://github.com/user-attachments/assets/97bbadac-d930-46ae-9df8-033bd81ab6ce" />

Shrimply is a simple yet powerful cross-platform video editor.

System requirements:
- GPU: NVIDIA (Turing–Blackwell) | AMD or Intel with Vulkan 1.3 (Linux GTK) | Apple Silicon GPU
- OS: Fedora 44 or equivalent | macOS 15+ | Windows 10+ (Community support)
- CPU: X86-64 (Linux/Windows) | Apple Silicon (macOS)
- Display environment: Wayland is required for Linux

For Android requirements and platform-specific installation steps, see
[Editor Installation](docs/source/editor/install.md).

Platform support status:

<img width="300" height="396" alt="platformsupport-" src="https://github.com/user-attachments/assets/2631184e-ad24-4cb5-80ff-d2af377933ca" />

Shrimply is by large a personal software, which means you should expect:

- Major changes in behavior
- Extremely frequent updates when I am editing a video
- Slop
- Undocumented footguns
- Lack of QA on machines that I don't have

However, if you noticed any performance/correctness issue, please open [issues](https://github.com/soirihiroka/shrimply/issues). I will look into it.

See the [documentation](https://shrimply.pages.dev/docs/) for more.

## Contributing

Contributions are welcome.

- Report and investigate [issues](https://github.com/soirihiroka/shrimply/issues)
- Improve the documentation
- Translate the interface
- Test editing workflows and project importers

Read the [contribution terms](CONTRIBUTING.md) before submitting.

## License

Shrimply is licensed under the GNU General Public License, version 3 or later.
See [LICENSE](LICENSE).

Shrimply itself is free software, but some features depend on components that
are not free software. These include NVIDIA's [CUDA Toolkit and display
driver](https://docs.nvidia.com/cuda/eula/), [OptiX
SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow
SDK](https://developer.nvidia.com/optical-flow-sdk), and [Video Codec
SDK](https://developer.nvidia.com/video-codec-sdk), as well as separately
licensed model weights. Those components retain their own license terms; see
the [license documentation](docs/source/extra/licenses.md) and
[third-party notices](THIRDPARTY.md) for details.

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=soirihiroka/shrimply&type=Date)](https://www.star-history.com/#soirihiroka/shrimply&Date)
