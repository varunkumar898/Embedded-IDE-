import os

os.makedirs("resources/icons", exist_ok=True)

HDR = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'
FTR = '</svg>\n'

ICONS = {
    "select": '<path d="M5 3l14 9-6 1.5L10.5 20z"/>',
    "wire_route": '<circle cx="5" cy="18" r="2"/><circle cx="19" cy="6" r="2"/><path d="M7 18h4l6-10v-2"/>',
    "via": '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.5"/>',
    "delete": '<path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 13h10l1-13"/><path d="M10 11v6M14 11v6"/>',
    "rotate": '<path d="M20 12a8 8 0 1 1-2.3-5.6"/><path d="M20 4v4h-4"/>',
    "mirror_h": '<path d="M12 3v18"/><path d="M4 8l5 4-5 4z"/><path d="M20 8l-5 4 5 4z"/>',
    "mirror_v": '<path d="M3 12h18"/><path d="M8 4l4 5 4-5z"/><path d="M8 20l4-5 4 5z"/>',
    "align_left": '<path d="M4 4v16"/><rect x="8" y="6" width="10" height="4"/><rect x="8" y="14" width="6" height="4"/>',
    "align_right": '<path d="M20 4v16"/><rect x="6" y="6" width="10" height="4"/><rect x="10" y="14" width="6" height="4"/>',
    "align_top": '<path d="M4 4h16"/><rect x="6" y="8" width="4" height="10"/><rect x="14" y="8" width="4" height="6"/>',
    "align_bottom": '<path d="M4 20h16"/><rect x="6" y="6" width="4" height="10"/><rect x="14" y="10" width="4" height="6"/>',
    "align_center_h": '<path d="M12 4v16"/><rect x="6" y="6" width="12" height="4"/><rect x="8" y="14" width="8" height="4"/>',
    "align_center_v": '<path d="M4 12h16"/><rect x="6" y="6" width="4" height="12"/><rect x="14" y="8" width="4" height="8"/>',
    "distribute_h": '<path d="M5 4v16M19 4v16"/><rect x="10" y="7" width="4" height="10"/>',
    "distribute_v": '<path d="M4 5h16M4 19h16"/><rect x="7" y="10" width="10" height="4"/>',
    "zoom_in": '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M11 8v6M8 11h6"/>',
    "zoom_out": '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M8 11h6"/>',
    "zoom_fit": '<path d="M4 8V4h4M16 4h4v4M4 16v4h4M16 20h4v-4"/><rect x="8" y="8" width="8" height="8"/>',
    "zoom_selection": '<path d="M4 4h4M10 4h4M16 4h4v4M20 10v4M4 8v4M4 16v4h4"/><circle cx="15" cy="15" r="4"/><path d="M21 21l-3-3"/>',
    "undo": '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
    "redo": '<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
    "grid": '<circle cx="6" cy="6" r="1"/><circle cx="12" cy="6" r="1"/><circle cx="18" cy="6" r="1"/><circle cx="6" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="18" cy="12" r="1"/><circle cx="6" cy="18" r="1"/><circle cx="12" cy="18" r="1"/><circle cx="18" cy="18" r="1"/>',
    "snap": '<path d="M6 5v7a6 6 0 0 0 12 0V5"/><path d="M6 5h3v7a3 3 0 0 0 6 0V5h3"/>',
    "drc": '<path d="M12 3l8 3v6c0 5-3.5 8.5-8 10-4.5-1.5-8-5-8-10V6z"/><path d="M9 12l2 2 4-4"/>',
    "export_gerber": '<path d="M4 15v4h16v-4"/><path d="M12 15V4M8 8l4-4 4 4"/>',
    "save": '<path d="M5 4h11l3 3v13H5z"/><path d="M8 4v5h7V4"/><rect x="8" y="13" width="8" height="7"/>',
    "print": '<path d="M6 9V4h12v5"/><rect x="4" y="9" width="16" height="7"/><path d="M6 14h12v6H6z"/>',
    "net_label": '<path d="M4 12l5-5h11v10H9z"/><circle cx="10" cy="12" r="1"/>',
    "junction": '<path d="M4 12h16M12 4v16"/><circle cx="12" cy="12" r="2.5"/>',
    "sync": '<path d="M4 12a8 8 0 0 1 14-5"/><path d="M18 3v4h-4"/><path d="M20 12a8 8 0 0 1-14 5"/><path d="M6 21v-4h4"/>',
    "view_2d": '<rect x="4" y="4" width="16" height="16"/><path d="M4 12h16M12 4v16"/>',
    "view_3d": '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5L12 12l8-4.5M12 12v9"/>',
    "stackup": '<path d="M4 7l8-3 8 3-8 3z"/><path d="M4 12l8 3 8-3"/><path d="M4 17l8 3 8-3"/>',
    "ground": '<path d="M12 4v8M5 12h14M8 16h8M10 20h4"/>',
    "no_connect": '<path d="M6 6l12 12M18 6L6 18"/>',
    "bus": '<path d="M4 18h6l8-10h2" stroke-width="2.6"/>',
    "bus_entry": '<path d="M5 19l14-14M13 5h6v6"/>',
    "sheet": '<rect x="5" y="4" width="14" height="16"/><path d="M9 9h6M9 13h6"/>',
    "rect_shape": '<rect x="4" y="6" width="16" height="12"/>',
    "circle_shape": '<circle cx="12" cy="12" r="7"/>',
    "text_tool": '<path d="M5 6h14M12 6v13M9 19h6"/>',
    "highlight_net": '<path d="M4 12h6l3-5 3 10 2-5h2"/>',
}

for k, body in ICONS.items():
    with open(f"resources/icons/{k}.svg", "w", encoding="utf-8") as f:
        f.write(HDR + body + FTR)

print(f"Generated {len(ICONS)} SVG icons")
