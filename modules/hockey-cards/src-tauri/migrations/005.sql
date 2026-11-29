ALTER TABLE collection_images ADD COLUMN max_age INTEGER NOT NULL DEFAULT 86400 CHECK(max_age >= 0 AND max_age <= 86400);
PRAGMA user_version=5;
