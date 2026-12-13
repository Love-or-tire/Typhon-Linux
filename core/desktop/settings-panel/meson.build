panels_list += cappletname
desktop = 'gnome-@0@-panel.desktop'.format(cappletname)

i18n.merge_file(
  type: 'desktop',
  input: desktop + '.in',
  output: desktop,
  po_dir: po_dir,
  install: true,
  install_dir: control_center_desktopdir
)

panels_libs += static_library(
  cappletname,
  sources: files('cc-typhon-panel.c'),
  include_directories: [top_inc, common_inc],
  dependencies: common_deps + [dependency('json-glib-1.0')],
  c_args: cflags
)
