-- Only users created after this migration should see the prompt.
ALTER TABLE core.users ADD COLUMN username_setup_pending boolean NOT NULL DEFAULT false;
ALTER TABLE core.users ALTER COLUMN username_setup_pending SET DEFAULT true;
