# Capturing and annotating

Press **Print Screen**, or choose **Capture** in the icon's menu. Every monitor freezes at once, and
the capture is cut from that frozen picture, so nothing moves while you work.

## The region

| To | Do this |
| --- | --- |
| Choose a region | Drag with the left button. Hold Shift for a square |
| Move it | Drag from inside it, or use the arrow keys, one pixel at a time |
| Resize it | Drag one of its eight handles. Shift with a corner keeps the proportions |
| Resize it by one pixel | Shift with the arrow keys moves the right and bottom edges |
| Start over | Drag from outside it |

A label shows the size in pixels. Dragging the region against the edge of the screen makes it
smaller, and dragging back before you let go restores it.

The mouse actions work with the region cursor, the first button of the vertical bar. With a drawing
tool chosen, dragging draws instead.

## The tools

The vertical bar appears beside the region. From top to bottom:

| Tool | What it does |
| --- | --- |
| Region cursor | Chooses, moves and resizes the region |
| Move | Selects annotations you have already drawn |
| Pencil | Draws freely. A single click makes a dot |
| Line, Arrow | Drag from one end to the other |
| Rectangle, Ellipse | Drag from corner to corner. Shift makes a square or a circle |
| Highlighter | A wide translucent stroke |
| Text | See [Text and redaction](text-and-redaction.md#text) |
| Redaction | See [Text and redaction](text-and-redaction.md#redaction) |
| Color | Chooses the color |
| Undo | Undoes the last change |

A tool stays active after you draw, ready for the next annotation. Click it again to go back to the
region cursor.

**Size.** The mouse wheel changes the size of the next annotation, of the one you are drawing, or of
the one selected. Scrolling down makes it bigger. The [Preferences](preferences.md) can reverse that.

**Filled shapes.** Right-click the Rectangle or the Ellipse button and choose **Outline** or
**Filled** for the next ones. The choice lasts until the capture closes.

## Changing what you drew

Annotations stay editable until you copy or save. Choose **Move**, then:

| To | Do this |
| --- | --- |
| Select | Click the annotation |
| Move it | Drag it |
| Reshape it | Drag one of its handles. Shift keeps a rectangle's or an ellipse's proportions |
| Recolor it | Pick a color while it is selected |
| Change its size | Turn the mouse wheel |
| Switch it between outline and filled | Right-click a rectangle or an ellipse |
| Edit a text | Double-click it |
| Delete it | Press Delete |

Ctrl+Z undoes and Ctrl+Y, or Ctrl+Shift+Z, redoes. Annotations may reach outside the region: only
the part inside appears in the result.

## Colors

Click the color button for ready-made colors and a simple picker. Right-click it for more:

- **Advanced Colors…** opens a color wheel with opacity and with RGB, HSV, HSL, CMYK and Hex tabs,
  where you can type exact values.
- **Reset Color** goes back to the initial red.
- **Pick from Screen** turns the cursor into a magnifier that takes a color from the frozen screen
  and shows its code. Click, Enter or Space picks it, the arrow keys move by one pixel, and Esc or a
  right click cancels.

## Keeping the result

The horizontal bar, below the region, has these buttons:

| Button | Shortcut | What it does |
| --- | --- | --- |
| **Save to Gallery** | | Keeps the capture in the gallery, without copying it or saving a file |
| **Copy** | Ctrl+C | Copies the picture, and keeps it in the gallery |
| **Save** | Ctrl+S | Saves a PNG file where you choose, and keeps it in the gallery |
| **Close** | Esc | Leaves without keeping anything |

The [Preferences](preferences.md) can stop Copy and Save from also keeping the capture in the
gallery.

A copied picture stays out of the Windows clipboard history (Win+V) and of the clipboard synced
between computers, unless you turn that off in the Preferences.

> A saved PNG is an ordinary file, **not encrypted**. Anyone who can open the folder can see it.
