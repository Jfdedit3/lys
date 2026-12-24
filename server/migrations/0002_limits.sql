-- Mixed with the names that nobody has, so that the server answers as if they were taken.
CREATE TABLE server (
    secret bytea NOT NULL
);
INSERT INTO server (secret)
VALUES (decode(replace(gen_random_uuid()::text || gen_random_uuid()::text, '-', ''), 'hex'));

-- What is left of a deleted item now takes room too: 128 bytes, as `DELETED_BYTES` in `sync.rs`.
UPDATE accounts SET bytes = (
    SELECT coalesce(sum(coalesce(length(data), 128)), 0) FROM items WHERE account = accounts.id
);
