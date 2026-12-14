CREATE TABLE IF NOT EXISTS ledgers
(
    ledger_sequence UInt32,
    close_time DateTime('UTC'),
    hash String,
    protocol_version UInt32
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(close_time)
ORDER BY ledger_sequence
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;

CREATE TABLE IF NOT EXISTS transactions
(
    ledger_sequence UInt32,
    close_time DateTime('UTC'),
    transaction_index UInt32,
    hash String,
    source_account String,
    fee_account String,
    fee_charged Int64,
    successful Bool,
    result_code Int32,
    INDEX hash_idx hash TYPE bloom_filter GRANULARITY 4
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(close_time)
ORDER BY (ledger_sequence, transaction_index)
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;

CREATE TABLE IF NOT EXISTS operations
(
    ledger_sequence UInt32,
    close_time DateTime('UTC'),
    transaction_index UInt32,
    operation_index UInt32,
    source_account String,
    kind LowCardinality(String),
    body String,
    result Nullable(String),
    return_value Nullable(String)
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(close_time)
ORDER BY (ledger_sequence, transaction_index, operation_index)
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;

CREATE TABLE IF NOT EXISTS events
(
    ledger_sequence UInt32,
    close_time DateTime('UTC'),
    transaction_index UInt32,
    event_index UInt32,
    operation_index Nullable(UInt32),
    contract_id String,
    kind LowCardinality(String),
    topics Array(String),
    data String,
    xdr String CODEC(ZSTD(3))
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(close_time)
ORDER BY (contract_id, ledger_sequence, transaction_index, event_index)
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;

CREATE TABLE IF NOT EXISTS address_activity
(
    address String,
    ledger_sequence UInt32,
    transaction_index UInt32,
    operation_index Nullable(UInt32),
    role LowCardinality(String)
)
ENGINE = MergeTree
ORDER BY (address, ledger_sequence, transaction_index)
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;

CREATE TABLE IF NOT EXISTS checkpoint
(
    plugin LowCardinality(String),
    ledger_sequence UInt32,
    written_at DateTime('UTC') DEFAULT now()
)
ENGINE = ReplacingMergeTree(ledger_sequence)
ORDER BY plugin
SETTINGS fsync_after_insert = 1, fsync_part_directory = 1;
