# Icons

- Use the bundled icon catalog on every platform. Look in `external/adwaita-icon-theme/Adwaita/symbolic` first, then in `external/icon-development-kit/icons`.
- Reference stock icons by catalog name. Bundle their SVGs from `external` through `build.rs`. Keep `assets/icons` for project-specific artwork only, and add custom icons only when explicitly requested.
- Use the pinned libpanel artwork in `external/libpanel-icons` for `panel-bottom-symbolic`.
