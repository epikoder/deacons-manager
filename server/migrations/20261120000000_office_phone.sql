-- The office's own number (Settings → Customer contact). Storefront thank-you pages tell the customer which number
-- the office will call from and may call back, instead of any store's own number. Starts as the number the Prep50
-- thank-you page already carried; the office can change it.
INSERT INTO server.setting (key, value) VALUES ('office_phone', '"07039917822"') ON CONFLICT (key) DO NOTHING;
