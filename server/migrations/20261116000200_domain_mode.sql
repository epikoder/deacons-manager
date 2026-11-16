-- How an address shows the store: `stub` (the affiliate pastes a small snippet into their own hosting) or
-- `hosted` (the domain is pointed at this system, which serves the page itself). Every existing address keeps
-- working as a stub.
ALTER TABLE affiliates.domain
    ADD COLUMN IF NOT EXISTS mode text NOT NULL DEFAULT 'stub' CHECK (mode IN ('stub', 'hosted'));
