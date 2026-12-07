# Avatar packs

Dixie's portrait (in the Decky panel and the in-game overlay) comes from an **avatar pack**: a folder with a few square images and an `avatar.json`. Anyone can make one and send it as a pull request. Once merged, it shows up in the panel under **Avatar**.

## How the portrait is animated

The portrait isn't a set of animation frames. It's one still picture plus a few **patches** laid over it:

| Layer | What it is | Required |
|---|---|---|
| `base` | The idle picture: eyes open, mouth closed. Opaque. | yes |
| `mouth_half` | Only the mouth area, slightly open; transparent everywhere else. Faded in by voice loudness while Dixie talks. | recommended |
| `mouth_open` | Mouth wide open (plus chin if it moves); transparent elsewhere. Shown faintly on loud peaks only. | no |
| `eyes_closed` | Closed eyelids; transparent elsewhere. Faded in for ~150 ms every few seconds (blinking). | no |
| `glow` | Only the light sources (neon lines, glowing eyes, LEDs) on a transparent background. Added on top as light, brighter while she talks, pulsing while she listens. | no |

On top of the layers Dixie draws its own state effects: a coloured frame and vignette, scanlines, a glitch while thinking, a scanner sweep while looking at the screen. Without `mouth_half` the mouth doesn't move. Without `eyes_closed` she doesn't blink.

Each patch is cut from a picture of **the same character in exactly the same framing** (eyes closed, mouth open). Then it's feathered with a soft mask so it blends into `base` without a visible edge. If the patches are misaligned by even a few pixels, the face "jumps" when they fade in.

## Pack format

```
ui/public/avatars/<id>/
  avatar.json
  base.webp
  mouth-half.webp
  mouth-open.webp
  eyes-closed.webp
  glow.webp
  README.md        (optional: credits, how it was made)
  LICENSE          (optional: full license text)
```

- `<id>` is the folder name: lowercase letters, digits and `-`, up to 32 characters (`neon-fox`, `robo-cat-2`).
- Every layer is **640×640 pixels**, WebP or PNG. Patches need an alpha channel.
- At most **256 KB per file** and **768 KB per pack**. WebP at quality ~80 fits easily: Dixie's own pack weighs about 120 KB.
- No other files: no scripts, no source PSDs.

### avatar.json

```json
{
  "format": 1,
  "name": "Neon Fox",
  "author": "your-github-name",
  "license": "CC-BY-4.0",
  "url": "https://github.com/your-github-name",
  "layers": {
    "base": "base.webp",
    "mouth_half": "mouth-half.webp",
    "mouth_open": "mouth-open.webp",
    "eyes_closed": "eyes-closed.webp",
    "glow": "glow.webp"
  },
  "eyes": [[404, 212]],
  "max_open": 0.35,
  "tint": { "idle": "#7ad7ff" },
  "personality": "Quick-witted neon fox — playful, energetic, and always rooting for you."
}
```

| Field | Meaning |
|---|---|
| `format` | Always `1` for now. |
| `name` | Shown in the panel's list. |
| `author` | Your name or GitHub handle; shown under the list. |
| `license` | SPDX id of the artwork's license. Prefer `CC-BY-4.0`, `CC-BY-SA-4.0`, `CC0-1.0` or `MIT`. |
| `url` | Optional, an `https://` link to you or the work. |
| `layers` | File names of the layers above. Only `base` is required. |
| `eyes` | Optional, up to 4 `[x, y]` points in layer pixels (0–640): each gets a soft glow in the state colour. Use it for a glowing / cybernetic eye; leave it out for ordinary eyes. |
| `max_open` | Optional, 0–1, default 0.35: how strongly `mouth_open` shows at the loudest. Raise it if your wide-mouth patch looks good. |
| `tint` | Optional per-state colours (`#rrggbb`) for the frame and eye glow. States: `connecting`, `idle`, `listening`, `thinking`, `looking`, `speaking`, `error`. Defaults: idle amber, listening cyan, thinking violet, looking yellow, speaking orange, error red. |
| `personality` | Optional 1–240 character description of the character's speaking style (used when the panel's **Personality** is set to *Match avatar*). |

## Making the layers

The best results come from **real edited stills** of one character (using Midjourney Editor `Vary Region`, Photoshop Generative Fill, or any inpainting tool) rather than painting effects on top. Generating each expression from scratch causes the head to shift by several pixels and "jump" during speech and blinking.

### 1. Generate the base portrait

Aim for a square (`--ar 1:1`) head-and-shoulders framing with the face centred, mouth and eyes unobstructed by hair or hands, and a dark background that blends into the vignette.

Append a framing tail like this to your character/style prompt in Midjourney:

```text
, head and shoulders portrait, facing straight forward, centered face, eye-level camera, looking directly at viewer, neutral calm expression, eyes open, mouth gently closed, unobstructed face and lips, dark moody background, clean rim lighting, sharp focus --ar 1:1
```

> **Tip:** If your favourite generation already has slightly parted lips, keep it as `talk.png` and inpaint the closed mouth as `base.png` instead.

### 2. Create the 3 expression variants (Inpaint / `Vary Region`)

Open the base image in **Midjourney Editor (`Vary Region`)** (or another inpaint tool) and brush **only** the region that should change:

- **`talk.png` (`mouth_half`, brush only the mouth):**
  ```text
  mouth slightly open speaking softly, natural relaxed lips, matching skin texture and lighting
  ```
- **`open.png` (`mouth_open`, brush the mouth and chin):**
  ```text
  mouth open mid-speech, jaw slightly lowered, natural lips and teeth, matching lighting
  ```
- **`blink.png` (`eyes_closed`, brush only the eyes and eyelids — avoid nearby glowing implants or hair):**
  ```text
  both eyes gently closed mid-blink, relaxed natural eyelids and eyelashes, matching lighting
  ```

For non-human characters, adapt the same idea to their anatomy:
- **Robots / AI cores** (see `ui/public/avatars/ai-core/`): a closing camera-aperture shutter for `eyes_closed`, and a brightening iris/core flare for `mouth_half` and `mouth_open`.
- **Mechanical skulls** (see `ui/public/avatars/retro-hardcore/`): hinged jaw drop for speech, darkened LED socket / closed optic shutter for blinking.
- **Creatures** (see `ui/public/avatars/lovecraft/`): parted tentacles or glowing maw for speech, reptilian eyelids for blinking.

### 3. Align, cut feathered patches, and export

1. **Check alignment first.** AI editors sometimes shift or scale the whole image by 1–3% (10–20 px). Before cutting patches, align `talk`, `open`, and `blink` onto `base` using fixed landmarks (nose bridge, forehead, implants). [`tools/avatar/build_assets.py`](../tools/avatar/build_assets.py) includes a correlation-based `--search` aligner you can copy and adapt.
2. **Crop identically to 640×640.** Centre the character in the square and leave a little breathing room at the bottom if a jaw drops down in `open.png`.
3. **Cut soft-edged patches.** For `mouth-half`, `mouth-open`, and `eyes-closed`, keep only the changed region and feather the alpha mask (Gaussian blur ~14–24 px) so it blends invisibly into `base`.
4. **Optional `glow` layer.** Keep only the bright neon/LED pixels on transparency (selecting by hue and high brightness works well). Skip `glow` on photorealistic portraits where warm light reflects onto skin — additive (`lighter`) blending during speech can overexpose the face.
5. **Save as WebP** (quality ~82–85 keeps most packs around 90–250 KB) and write `avatar.json`.

### Built-in examples

Look at the existing packs under `ui/public/avatars/` for reference:

- `dixie` — photorealistic portrait (aligned MJ edits, no `glow`)
- `neko-operator` — stylized anime character with cyan/magenta `glow`
- `retro-hardcore` — mechanical skull with hinged jaw, optic shutter blink, green `glow` and `eyes` glow point
- `lovecraft` — eldritch creature with parted tentacles/maw, reptilian blink, and bioluminescent `glow`
- `ai-core` — mechanical AI sphere with aperture-shutter blink and voice-reactive lens flare

## Check and preview

```bash
pip install pillow
python3 tools/avatar/check.py ui/public/avatars/<id> --preview preview.png
```

`check.py` tells you what's wrong (sizes, weight, transparency, manifest fields). `preview.png` shows idle | talking | wide mouth | blink | glow side by side, so you can spot misaligned patches before anyone else does.

To see it live, run the core and open `http://127.0.0.1:7777`. Or put the pack on the Deck without a PR (below) and pick it in the panel.

## Local packs (no pull request)

Copy the pack folder to `~/.config/dixie/avatars/<id>/` on the Deck (or set `DIXIE_AVATAR_DIR`). It appears in the panel's **Avatar** list the next time the panel connects. A local pack with the same id as a built-in one is ignored.

## Sending it in

1. Fork the repo and add your folder under `ui/public/avatars/`.
2. Run `check.py` until it says `ok`.
3. Open a pull request with the preview image in the description.

CI runs the same check and attaches previews. Before merging, the maintainer looks at the artwork itself. Packs are **not** accepted when they:

- use characters, art or likenesses you don't have the rights to (characters from games, films or anime, real people, other artists' work);
- contain sexual content, gore or hateful imagery;
- are a re-colour of an existing pack without a meaningful change.

By sending a pack you confirm that you made it (or have the right to share it) under the license you put in `avatar.json`.
