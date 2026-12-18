typhon_panels = [
  'typhon',
  'dynamic-island',
  'tweaks',
]
panels_list += typhon_panels

foreach name : typhon_panels
  desktop = 'gnome-@0@-panel.desktop'.format(name)
  i18n.merge_file(
    type: 'desktop',
    input: desktop + '.in',
    output: desktop,
    po_dir: po_dir,
    install: true,
    install_dir: control_center_desktopdir
  )
endforeach

install_data(
  'typhon-symbolic.svg',
  install_dir: join_paths(get_option('datadir'), 'icons', 'hicolor', 'scalable', 'apps')
)

panels_libs += static_library(
  cappletname,
  sources: files(
    'cc-typhon-panel.c',
    'cc-typhon-island.c',
    'cc-typhon-tweaks.c',
  ),
  include_directories: [top_inc, common_inc],
  dependencies: common_deps + [dependency('json-glib-1.0')],
  c_args: cflags
)
