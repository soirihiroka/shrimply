# Icons

- Use the bundled icon catalog on every platform. Look in `external/adwaita-icon-theme/Adwaita/symbolic` first, then in `external/icon-development-kit/icons`.
- Reference stock icons by catalog name. Bundle their SVGs from `external` through `build.rs`. Keep `assets/icons` for project-specific artwork and the pinned libpanel `panel-bottom-symbolic.svg`.
- Require an explicit user request before copying an icon into `assets/icons` or adding a custom icon.
