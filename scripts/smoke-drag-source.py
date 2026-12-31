"""A small window that drags one folder, for scripts/smoke-linux.sh."""

import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

uri = GLib.filename_to_uri(sys.argv[1], None)
window = Gtk.Window(title="Smoke drag source")
window.set_default_size(200, 200)
box = Gtk.EventBox()
box.add(Gtk.Label(label="drag me"))
window.add(box)
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
box.drag_source_add_uri_targets()


def send(_widget, _context, data, _info, _time):
    data.set_uris([uri])
    print("data-sent", flush=True)


box.connect("drag-data-get", send)
box.connect("drag-end", lambda *_: print("drag-end", flush=True))
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
