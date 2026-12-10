-- Colour chosen for a calendar: one hue of the DESIGN.md data palette as text
-- ("350", "22", …), NULL for the automatic colour (chosen by source id).
ALTER TABLE sources ADD COLUMN color TEXT;
