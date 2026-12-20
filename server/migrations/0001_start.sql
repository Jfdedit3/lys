-- Names, dates, sizes and encrypted bytes. The keys never reach this database.

CREATE TABLE accounts (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name         text   NOT NULL UNIQUE,
    -- What the browser mixes with the password to make its keys.
    salt         bytea  NOT NULL,
    -- SHA-256 of a key made from the password, then of one made from the recovery key.
    auth         bytea  NOT NULL,
    recovery     bytea  NOT NULL,
    -- The key of the data, encrypted once with the password and once with the recovery key.
    key          bytea  NOT NULL,
    recovery_key bytea  NOT NULL,
    -- Number of the last change.
    seq          bigint NOT NULL DEFAULT 0,
    bytes        bigint NOT NULL DEFAULT 0,
    created      timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE devices (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account bigint NOT NULL REFERENCES accounts ON DELETE CASCADE,
    token   bytea  NOT NULL UNIQUE,
    seen    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX devices_account ON devices (account);

CREATE TABLE items (
    account bigint NOT NULL REFERENCES accounts ON DELETE CASCADE,
    id      bytea  NOT NULL,
    seq     bigint NOT NULL,
    -- Nothing once the item is deleted, so that the other devices delete it too.
    data    bytea,
    changed timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (account, id)
);
CREATE INDEX items_seq ON items (account, seq);
CREATE INDEX items_deleted ON items (changed) WHERE data IS NULL;

-- Tabs sent to a device that has not read them yet.
CREATE TABLE messages (
    id     bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    device bigint NOT NULL REFERENCES devices ON DELETE CASCADE,
    data   bytea  NOT NULL,
    sent   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX messages_device ON messages (device);

CREATE TABLE shares (
    id      text   PRIMARY KEY,
    account bigint NOT NULL REFERENCES accounts ON DELETE CASCADE,
    data    bytea  NOT NULL,
    -- Its name, for the list that only its owner can read.
    label   bytea  NOT NULL,
    expires timestamptz NOT NULL
);
CREATE INDEX shares_account ON shares (account);
CREATE INDEX shares_expires ON shares (expires);
