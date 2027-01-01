-- Only sums. No row belongs to a single message.
CREATE TABLE sums (
  day TEXT NOT NULL,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  messages INTEGER NOT NULL,
  times INTEGER NOT NULL,
  PRIMARY KEY (day, kind, name)
) WITHOUT ROWID;
