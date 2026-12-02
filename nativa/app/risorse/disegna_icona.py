"""Disegna l'icona di Pagine: un quadrato arrotondato scuro con due lettere, «Pg».

Produce icona.png (per la finestra) e icona.ico (per l'eseguibile).
Uso: python disegna_icona.py
Richiede Pillow e il carattere Segoe UI Bold di Windows.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

QUI = Path(__file__).parent
LATO = 1024  # si disegna in grande e poi si riduce: i bordi vengono più puliti

FONDO = (24, 30, 54, 255)        # blu notte
BORDO = (53, 116, 240, 255)      # il blu dell'app
LETTERE = (138, 180, 255, 255)   # lo stesso blu, più chiaro

immagine = Image.new("RGBA", (LATO, LATO), (0, 0, 0, 0))
penna = ImageDraw.Draw(immagine)

margine = 40
raggio = 200
spessore = 36
penna.rounded_rectangle(
    (margine, margine, LATO - margine, LATO - margine),
    radius=raggio,
    fill=FONDO,
    outline=BORDO,
    width=spessore,
)

carattere = ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf", 520)
testo = "Pg"
sinistra, alto, destra, basso = penna.textbbox((0, 0), testo, font=carattere)
x = (LATO - (destra - sinistra)) / 2 - sinistra
# La «g» scende sotto la riga: si centra sull'altezza della «P», un poco più in alto.
y = (LATO - (basso - alto)) / 2 - alto - 10
penna.text((x, y), testo, font=carattere, fill=LETTERE)

immagine.resize((256, 256), Image.LANCZOS).save(QUI / "icona.png")
immagine.save(QUI / "icona.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("Scritte icona.png e icona.ico in", QUI)
