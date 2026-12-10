# Icon Development Kit

![Icon Guidelines](doc/icon-development-kit-guidelines.png)

This project provides symbolic icon assets to be used by application developers. It is liberally licensed (CC0) not to excluding any kind of application, including proprietary.

Not everything in the kit is listed in the gallery — a few extras are kept hidden for the curious to find.

## Design Workflow

New powerful rendering system for symbolic icons is in the making (and its initial revision already shipping with gtk). 

See [this document](https://pad.gnome.org/MvMpB056TkyMpraVfx7IFQ#) for an up to date information on how to design symbolic icons for GNOME apps.

## Shaper

Because the new icons are not just a simple SVG as was the case in the past, specific tooling has been created to compose the symbolic icons for GNOME. As the tooling is still in its infancy, please consult the [Getting Started with Shaper](https://pad.gnome.org/5cepvWaYSIuf_Nagpnitlw) document.

## Drive-by Design Notes

- Shaper is not stable, things might not be accurate
- Naming icons -symbolic will make gtk use the old rendering path with specific legacy way to recolor.
- If varying stroke width paths are overlaid, you might get unwanted alpha stacking rendering. To avoid it you have to use the old rendering method. The best way is to add `gpa:rendering=symbolic` attribute to the svg.
