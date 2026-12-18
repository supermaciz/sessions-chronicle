install_data(
  '@0@.svg'.format(application_id),
  install_dir: iconsdir / 'hicolor' / 'scalable' / 'apps'
)

install_data(
  '@0@-symbolic.svg'.format(base_id),
  install_dir: iconsdir / 'hicolor' / 'symbolic' / 'apps',
  rename: '@0@-symbolic.svg'.format(application_id)
)

# Assistant symbolic icons. The app looks up the plain name. Activities search
# uses the app-id-prefixed copy, which is the name Flatpak exports.
tool_symbolic_icons = [
  'claude-code-symbolic.svg',
  'codex-symbolic.svg',
  'kimi-code-symbolic.svg',
  'opencode-symbolic.svg',
]

foreach icon : tool_symbolic_icons
  install_data(
    icon,
    install_dir: iconsdir / 'hicolor' / 'symbolic' / 'apps',
  )
  install_data(
    icon,
    install_dir: iconsdir / 'hicolor' / 'symbolic' / 'apps',
    rename: '@0@-@1@'.format(application_id, icon),
  )
endforeach
