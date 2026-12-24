project('mosaic-bench-gtk', 'c',
  version: '0.0.0',
  meson_version: '>= 1.0.0',
  default_options: ['c_std=gnu17', 'warning_level=2', 'buildtype=release', 'b_lto=true', 'strip=true'])

gnome = import('gnome')
gtk = dependency('gtk4', version: '>= 4.12')

foreach program : ['counter', 'todo', 'rows']
  executable(program, program / 'main.c',
    gnome.compile_resources(program, program / 'resources.gresource.xml', source_dir: program),
    dependencies: gtk)
endforeach
