//! Types for the [FT.INFO](https://redis.io/docs/latest/commands/ft.info/) command.
//!
//! [`InfoReply`] parses the `FT.INFO` reply of both RESP2 and RESP3 into the same values.
//! Typed fields hold the common entries. The `other` map of each type holds the entries
//! that have no typed field, as the server sent them.
//!
//! # Example
//!
//! ```rust,no_run
//! use redis::{Commands, search::InfoReply};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let info: InfoReply = con.ft_info("products")?;
//! println!("{} has {} documents", info.index_name, info.num_docs);
//! for attribute in &info.attributes {
//!     println!("{} is a {} field", attribute.attribute, attribute.field_type);
//! }
//! # Ok(())
//! # }
//! ```

use crate::errors::ParsingError;
use crate::types::{FromRedisValue, Value, from_redis_value};
use std::collections::HashMap;

/// Attribute flags that RESP2 sends as single words, with no value after them.
const ATTRIBUTE_FLAGS: &[&str] = &[
    "SORTABLE",
    "UNF",
    "NOSTEM",
    "NOINDEX",
    "CASESENSITIVE",
    "WITHSUFFIXTRIE",
    "INDEXEMPTY",
    "INDEXMISSING",
];

/// The reply to `FT.INFO`.
///
/// A field is `None` when the reply does not contain its entry.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct InfoReply {
    /// The index name.
    pub index_name: String,
    /// The index options set at creation, such as `NOOFFSETS`.
    pub index_options: Vec<String>,
    /// How the index selects and scores documents.
    pub index_definition: IndexDefinition,
    /// One entry for each attribute of the schema.
    pub attributes: Vec<AttributeInfo>,
    /// The number of documents in the index.
    pub num_docs: u64,
    /// The largest document ID that the index has assigned.
    pub max_doc_id: Option<u64>,
    /// The number of distinct terms.
    pub num_terms: Option<u64>,
    /// The number of records in the inverted indexes.
    pub num_records: Option<u64>,
    /// The memory that the inverted indexes use, in megabytes.
    pub inverted_sz_mb: Option<f64>,
    /// The memory that the vector indexes use, in megabytes.
    pub vector_index_sz_mb: Option<f64>,
    /// The number of blocks in the inverted indexes.
    pub total_inverted_index_blocks: Option<u64>,
    /// The memory that the term offsets use, in megabytes.
    pub offset_vectors_sz_mb: Option<f64>,
    /// The memory that the document table uses, in megabytes.
    pub doc_table_size_mb: Option<f64>,
    /// The memory that the sortable values use, in megabytes.
    pub sortable_values_size_mb: Option<f64>,
    /// The memory that the key table uses, in megabytes.
    pub key_table_size_mb: Option<f64>,
    /// The memory that the tag fields use beyond their inverted indexes, in megabytes.
    pub tag_overhead_sz_mb: Option<f64>,
    /// The memory that the text fields use beyond their inverted indexes, in megabytes.
    pub text_overhead_sz_mb: Option<f64>,
    /// The memory that the whole index uses, in megabytes.
    pub total_index_memory_sz_mb: Option<f64>,
    /// The memory that the geoshape fields use, in megabytes.
    pub geoshapes_sz_mb: Option<f64>,
    /// The average number of records for each document.
    pub records_per_doc_avg: Option<f64>,
    /// The average size of a record, in bytes.
    pub bytes_per_record_avg: Option<f64>,
    /// The average number of offsets for each term.
    pub offsets_per_term_avg: Option<f64>,
    /// The average number of offset bits for each record.
    pub offset_bits_per_record_avg: Option<f64>,
    /// The number of documents that the index could not index.
    pub hash_indexing_failures: Option<u64>,
    /// The total time spent indexing, in milliseconds.
    pub total_indexing_time: Option<f64>,
    /// Non-zero while the index scans existing keys in the background.
    pub indexing: Option<u64>,
    /// The part of the existing keys that the index has scanned, from 0 to 1.
    pub percent_indexed: Option<f64>,
    /// The number of times the index was used.
    pub number_of_uses: Option<u64>,
    /// Non-zero while the index deletes its data in the background.
    pub cleaning: Option<u64>,
    /// Statistics of the garbage collector.
    pub gc_stats: Option<GcStats>,
    /// Statistics of the cursors.
    pub cursor_stats: Option<CursorStats>,
    /// The stop words of the index.
    pub stopwords_list: Option<Vec<String>>,
    /// The number of queries for each query dialect, keyed by names such as `dialect_2`.
    pub dialect_stats: Option<HashMap<String, u64>>,
    /// The indexing errors of the whole index.
    pub index_errors: Option<IndexErrors>,
    /// The statistics of each attribute.
    pub field_statistics: Option<Vec<FieldStatistics>>,
    /// The entries that have no field of their own.
    pub other: HashMap<String, Value>,
}

/// How an index selects and scores documents, from [`InfoReply::index_definition`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct IndexDefinition {
    /// The type of the indexed keys, such as `HASH` or `JSON`.
    pub key_type: String,
    /// The key prefixes that the index selects.
    pub prefixes: Vec<String>,
    /// The filter expression that the index applies to documents.
    pub filter: Option<String>,
    /// The default language of the documents.
    pub default_language: Option<String>,
    /// The document field that holds the language of the document.
    pub language_field: Option<String>,
    /// The default score of the documents.
    pub default_score: Option<f64>,
    /// The document field that holds the score of the document.
    pub score_field: Option<String>,
    /// The document field that holds the payload of the document.
    pub payload_field: Option<String>,
    /// Whether the index selects all keys.
    pub indexes_all: Option<bool>,
    /// The entries that have no field of their own.
    pub other: HashMap<String, Value>,
}

/// One attribute of the schema, from [`InfoReply::attributes`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AttributeInfo {
    /// The document field or JSON path that the attribute indexes.
    pub identifier: String,
    /// The name that queries use for the attribute.
    pub attribute: String,
    /// The field type, such as `TEXT`, `TAG` or `VECTOR`.
    pub field_type: String,
    /// The weight of a text attribute.
    pub weight: Option<f64>,
    /// The separator of a tag attribute.
    pub separator: Option<String>,
    /// The flags of the attribute, such as `SORTABLE` or `NOSTEM`.
    pub flags: Vec<String>,
    /// The entries that have no field of their own, such as the settings of a vector attribute.
    pub other: HashMap<String, Value>,
}

/// Statistics of the garbage collector, from [`InfoReply::gc_stats`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct GcStats {
    /// The memory that the garbage collector has freed, in bytes.
    pub bytes_collected: Option<f64>,
    /// The total run time of the garbage collector, in milliseconds.
    pub total_ms_run: Option<f64>,
    /// The number of garbage collector cycles.
    pub total_cycles: Option<f64>,
    /// The average length of a cycle, in milliseconds.
    pub average_cycle_time_ms: Option<f64>,
    /// The length of the last cycle, in milliseconds.
    pub last_run_time_ms: Option<f64>,
    /// The number of numeric tree nodes that the garbage collector skipped.
    pub gc_numeric_trees_missed: Option<f64>,
    /// The number of blocks that the garbage collector could not clean.
    pub gc_blocks_denied: Option<f64>,
}

/// Statistics of the cursors, from [`InfoReply::cursor_stats`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CursorStats {
    /// The number of idle cursors of all indexes.
    pub global_idle: Option<u64>,
    /// The number of cursors of all indexes.
    pub global_total: Option<u64>,
    /// The maximum number of cursors of this index.
    pub index_capacity: Option<u64>,
    /// The number of cursors of this index.
    pub index_total: Option<u64>,
}

/// Indexing errors, from [`InfoReply::index_errors`] and [`FieldStatistics::index_errors`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct IndexErrors {
    /// The number of documents that could not be indexed.
    pub indexing_failures: Option<u64>,
    /// The last indexing error.
    pub last_indexing_error: Option<String>,
    /// The key of the document that caused the last indexing error.
    pub last_indexing_error_key: Option<String>,
    /// The status of the background scan of existing keys.
    pub background_indexing_status: Option<String>,
}

/// The statistics of one attribute, from [`InfoReply::field_statistics`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldStatistics {
    /// The document field or JSON path that the attribute indexes.
    pub identifier: String,
    /// The name that queries use for the attribute.
    pub attribute: String,
    /// The indexing errors of the attribute.
    pub index_errors: Option<IndexErrors>,
    /// The entries that have no field of their own, such as the memory of a vector attribute.
    pub other: HashMap<String, Value>,
}

/// The entries of a reply, keyed by name, from a RESP3 map or a RESP2 flat array.
struct Entries {
    reply: &'static str,
    entries: HashMap<String, Value>,
}

impl Entries {
    fn new(reply: &'static str, value: Value) -> Result<Self, ParsingError> {
        let entries = from_redis_value(value)
            .map_err(|err| ParsingError::from(format!("{reply}: {}", err.description)))?;
        Ok(Self { reply, entries })
    }

    fn optional<T: FromRedisValue>(&mut self, name: &str) -> Result<Option<T>, ParsingError> {
        self.entries
            .remove(name)
            .map(|value| {
                from_redis_value(value).map_err(|err| {
                    ParsingError::from(format!("{} `{name}`: {}", self.reply, err.description))
                })
            })
            .transpose()
    }

    fn required<T: FromRedisValue>(&mut self, name: &str) -> Result<T, ParsingError> {
        self.optional(name)?
            .ok_or_else(|| ParsingError::from(format!("{} has no `{name}` entry", self.reply)))
    }

    fn into_other(self) -> HashMap<String, Value> {
        self.entries
    }
}

impl FromRedisValue for InfoReply {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO reply", v)?;
        Ok(Self {
            index_name: entries.required("index_name")?,
            index_options: entries.optional("index_options")?.unwrap_or_default(),
            index_definition: entries.required("index_definition")?,
            attributes: entries.required("attributes")?,
            num_docs: entries.required("num_docs")?,
            max_doc_id: entries.optional("max_doc_id")?,
            num_terms: entries.optional("num_terms")?,
            num_records: entries.optional("num_records")?,
            inverted_sz_mb: entries.optional("inverted_sz_mb")?,
            vector_index_sz_mb: entries.optional("vector_index_sz_mb")?,
            total_inverted_index_blocks: entries.optional("total_inverted_index_blocks")?,
            offset_vectors_sz_mb: entries.optional("offset_vectors_sz_mb")?,
            doc_table_size_mb: entries.optional("doc_table_size_mb")?,
            sortable_values_size_mb: entries.optional("sortable_values_size_mb")?,
            key_table_size_mb: entries.optional("key_table_size_mb")?,
            tag_overhead_sz_mb: entries.optional("tag_overhead_sz_mb")?,
            text_overhead_sz_mb: entries.optional("text_overhead_sz_mb")?,
            total_index_memory_sz_mb: entries.optional("total_index_memory_sz_mb")?,
            geoshapes_sz_mb: entries.optional("geoshapes_sz_mb")?,
            records_per_doc_avg: entries.optional("records_per_doc_avg")?,
            bytes_per_record_avg: entries.optional("bytes_per_record_avg")?,
            offsets_per_term_avg: entries.optional("offsets_per_term_avg")?,
            offset_bits_per_record_avg: entries.optional("offset_bits_per_record_avg")?,
            hash_indexing_failures: entries.optional("hash_indexing_failures")?,
            total_indexing_time: entries.optional("total_indexing_time")?,
            indexing: entries.optional("indexing")?,
            percent_indexed: entries.optional("percent_indexed")?,
            number_of_uses: entries.optional("number_of_uses")?,
            cleaning: entries.optional("cleaning")?,
            gc_stats: entries.optional("gc_stats")?,
            cursor_stats: entries.optional("cursor_stats")?,
            stopwords_list: entries.optional("stopwords_list")?,
            dialect_stats: entries.optional("dialect_stats")?,
            index_errors: entries.optional("Index Errors")?,
            field_statistics: entries.optional("field statistics")?,
            other: entries.into_other(),
        })
    }
}

impl FromRedisValue for IndexDefinition {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO index definition", v)?;
        Ok(Self {
            key_type: entries.required("key_type")?,
            prefixes: entries.optional("prefixes")?.unwrap_or_default(),
            filter: entries.optional("filter")?,
            default_language: entries.optional("default_language")?,
            language_field: entries.optional("language_field")?,
            default_score: entries.optional("default_score")?,
            score_field: entries.optional("score_field")?,
            payload_field: entries.optional("payload_field")?,
            indexes_all: entries.optional("indexes_all")?,
            other: entries.into_other(),
        })
    }
}

impl FromRedisValue for AttributeInfo {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let (value, mut flags) = match v {
            Value::Array(items) => split_flags(items)?,
            other => (other, Vec::new()),
        };
        let mut entries = Entries::new("FT.INFO attribute", value)?;
        if let Some(listed) = entries.optional::<Vec<String>>("flags")? {
            flags.extend(listed);
        }
        Ok(Self {
            identifier: entries.required("identifier")?,
            attribute: entries.required("attribute")?,
            field_type: entries.required("type")?,
            weight: entries.optional("WEIGHT")?,
            separator: entries.optional("SEPARATOR")?,
            flags,
            other: entries.into_other(),
        })
    }
}

/// Splits the single-word flags out of a flat attribute array, so that the rest pairs up.
fn split_flags(items: Vec<Value>) -> Result<(Value, Vec<String>), ParsingError> {
    let mut pairs = Vec::with_capacity(items.len());
    let mut flags = Vec::new();
    let mut items = items.into_iter().peekable();
    while let Some(item) = items.next() {
        let name: String = from_redis_value(item)
            .map_err(|err| ParsingError::from(format!("FT.INFO attribute: {}", err.description)))?;
        // Some servers send a flag name as a key with a 0 or 1 value, so a flag name
        // followed by 0 or 1 is a pair.
        if ATTRIBUTE_FLAGS.contains(&name.as_str()) && !items.peek().is_some_and(is_switch) {
            flags.push(name);
            continue;
        }
        let value = items.next().ok_or_else(|| {
            ParsingError::from(format!("FT.INFO attribute: `{name}` has no value"))
        })?;
        pairs.push(Value::SimpleString(name));
        pairs.push(value);
    }
    Ok((Value::Array(pairs), flags))
}

fn is_switch(value: &Value) -> bool {
    match value {
        Value::Int(number) => *number == 0 || *number == 1,
        Value::SimpleString(text) => text == "0" || text == "1",
        Value::BulkString(bytes) => bytes == b"0" || bytes == b"1",
        _ => false,
    }
}

impl FromRedisValue for GcStats {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO gc_stats", v)?;
        Ok(Self {
            bytes_collected: entries.optional("bytes_collected")?,
            total_ms_run: entries.optional("total_ms_run")?,
            total_cycles: entries.optional("total_cycles")?,
            average_cycle_time_ms: entries.optional("average_cycle_time_ms")?,
            last_run_time_ms: entries.optional("last_run_time_ms")?,
            gc_numeric_trees_missed: entries.optional("gc_numeric_trees_missed")?,
            gc_blocks_denied: entries.optional("gc_blocks_denied")?,
        })
    }
}

impl FromRedisValue for CursorStats {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO cursor_stats", v)?;
        Ok(Self {
            global_idle: entries.optional("global_idle")?,
            global_total: entries.optional("global_total")?,
            index_capacity: entries.optional("index_capacity")?,
            index_total: entries.optional("index_total")?,
        })
    }
}

impl FromRedisValue for IndexErrors {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO Index Errors", v)?;
        Ok(Self {
            indexing_failures: entries.optional("indexing failures")?,
            last_indexing_error: entries.optional("last indexing error")?,
            last_indexing_error_key: entries.optional("last indexing error key")?,
            background_indexing_status: entries.optional("background indexing status")?,
        })
    }
}

impl FromRedisValue for FieldStatistics {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.INFO field statistics", v)?;
        Ok(Self {
            identifier: entries.required("identifier")?,
            attribute: entries.required("attribute")?,
            index_errors: entries.optional("Index Errors")?,
            other: entries.into_other(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_redis_value;

    /// Parses a fixture that holds one RESP token on each line, indented to show the nesting.
    fn parse_fixture(fixture: &str) -> Value {
        let resp: String = fixture
            .lines()
            .map(|line| format!("{}\r\n", line.trim_start()))
            .collect();
        parse_redis_value(resp.as_bytes()).unwrap()
    }

    fn redis_resp2() -> InfoReply {
        InfoReply::from_redis_value(parse_fixture(include_str!("fixtures/redis_resp2.txt")))
            .unwrap()
    }

    fn redis_resp3() -> InfoReply {
        InfoReply::from_redis_value(parse_fixture(include_str!("fixtures/redis_resp3.txt")))
            .unwrap()
    }

    fn simple(text: &str) -> Value {
        Value::SimpleString(text.to_string())
    }

    fn attribute<'a>(reply: &'a InfoReply, name: &str) -> &'a AttributeInfo {
        reply
            .attributes
            .iter()
            .find(|attribute| attribute.attribute == name)
            .unwrap()
    }

    #[test]
    fn test_redis_reply() {
        let reply = redis_resp2();

        assert_eq!(reply.index_name, "products");
        assert!(reply.index_options.is_empty());
        assert_eq!(reply.index_definition.key_type, "HASH");
        assert_eq!(reply.index_definition.prefixes, vec!["product:"]);
        assert_eq!(reply.index_definition.default_score, Some(1.0));
        assert_eq!(reply.index_definition.indexes_all, Some(false));
        assert_eq!(reply.index_definition.filter, None);
        assert!(reply.index_definition.other.is_empty());

        assert_eq!(reply.num_docs, 2);
        assert_eq!(reply.max_doc_id, Some(2));
        assert_eq!(reply.num_terms, Some(4));
        assert_eq!(reply.num_records, Some(9));
        assert_eq!(reply.inverted_sz_mb, Some(7.123947143554688e-4));
        assert_eq!(reply.total_inverted_index_blocks, Some(8));
        assert_eq!(reply.total_index_memory_sz_mb, Some(0.009186744689941406));
        assert_eq!(reply.records_per_doc_avg, Some(4.5));
        assert_eq!(reply.hash_indexing_failures, Some(0));
        assert_eq!(reply.indexing, Some(0));
        assert_eq!(reply.percent_indexed, Some(1.0));
        assert_eq!(reply.number_of_uses, Some(1));
        assert_eq!(reply.cleaning, Some(0));
        assert_eq!(
            reply.stopwords_list,
            Some(vec!["bar".to_string(), "foo".to_string()])
        );
        assert_eq!(reply.dialect_stats.unwrap()["dialect_2"], 0);
        assert!(reply.other.is_empty());

        let gc_stats = reply.gc_stats.unwrap();
        assert_eq!(gc_stats.bytes_collected, Some(0.0));
        assert!(gc_stats.average_cycle_time_ms.unwrap().is_nan());
        assert_eq!(reply.cursor_stats.unwrap().index_capacity, Some(128));

        let index_errors = reply.index_errors.unwrap();
        assert_eq!(index_errors.indexing_failures, Some(0));
        assert_eq!(index_errors.last_indexing_error.as_deref(), Some("N/A"));
        assert_eq!(index_errors.last_indexing_error_key.as_deref(), Some("N/A"));
        assert_eq!(
            index_errors.background_indexing_status.as_deref(),
            Some("OK")
        );
    }

    #[test]
    fn test_redis_reply_attributes() {
        let reply = redis_resp2();
        assert_eq!(reply.attributes.len(), 4);

        let title = attribute(&reply, "name");
        assert_eq!(title.identifier, "title");
        assert_eq!(title.field_type, "TEXT");
        assert_eq!(title.weight, Some(2.0));
        assert_eq!(title.flags, vec!["SORTABLE", "NOSTEM"]);
        assert!(title.other.is_empty());

        let tags = attribute(&reply, "tags");
        assert_eq!(tags.field_type, "TAG");
        assert_eq!(tags.separator.as_deref(), Some(";"));
        assert_eq!(tags.flags, vec!["CASESENSITIVE"]);

        let price = attribute(&reply, "price");
        assert_eq!(price.field_type, "NUMERIC");
        assert!(price.flags.is_empty());

        let embedding = attribute(&reply, "embedding");
        assert_eq!(embedding.field_type, "VECTOR");
        assert!(embedding.flags.is_empty());
        assert_eq!(embedding.other["algorithm"], simple("HNSW"));
        assert_eq!(embedding.other["dim"], Value::Int(4));
        assert_eq!(embedding.other["M"], Value::Int(16));
    }

    #[test]
    fn test_redis_reply_field_statistics() {
        let field_statistics = redis_resp2().field_statistics.unwrap();
        assert_eq!(field_statistics.len(), 4);

        let title = &field_statistics[0];
        assert_eq!(title.identifier, "title");
        assert_eq!(title.attribute, "name");
        assert_eq!(
            title.index_errors.as_ref().unwrap().indexing_failures,
            Some(0)
        );
        assert!(title.other.is_empty());

        let embedding = &field_statistics[3];
        assert_eq!(embedding.attribute, "embedding");
        assert_eq!(embedding.other["memory"], Value::Int(0));
        assert_eq!(embedding.other["marked_deleted"], Value::Int(0));
    }

    #[test]
    fn test_redis_resp2_and_resp3_replies_are_equal() {
        let mut resp2 = redis_resp2();
        let mut resp3 = redis_resp3();
        // NaN is not equal to itself, so compare it apart from the rest.
        for reply in [&mut resp2, &mut resp3] {
            let gc_stats = reply.gc_stats.as_mut().unwrap();
            assert!(gc_stats.average_cycle_time_ms.take().unwrap().is_nan());
        }
        assert_eq!(resp2, resp3);
    }

    #[test]
    fn test_valkey_reply() {
        let reply = InfoReply::from_redis_value(parse_fixture(include_str!("fixtures/valkey.txt")))
            .unwrap();

        assert_eq!(reply.index_name, "products");
        assert!(reply.index_options.is_empty());
        assert_eq!(reply.index_definition.key_type, "HASH");
        assert_eq!(reply.index_definition.prefixes, vec!["product:"]);
        assert_eq!(reply.index_definition.default_score, Some(1.0));
        assert_eq!(reply.num_docs, 2);
        assert_eq!(reply.num_records, Some(6));
        assert_eq!(reply.num_terms, Some(4));
        assert_eq!(reply.hash_indexing_failures, Some(0));
        assert_eq!(reply.gc_stats, None);
        assert_eq!(reply.field_statistics, None);
        assert_eq!(reply.other["state"], simple("ready"));
        assert_eq!(
            reply.other["backfill_complete_percent"],
            Value::BulkString(b"1.000000".to_vec())
        );

        let title = attribute(&reply, "name");
        assert_eq!(title.field_type, "TEXT");
        assert_eq!(title.weight, Some(1.0));
        assert!(title.flags.is_empty());
        assert_eq!(title.other["NO_STEM"], simple("1"));

        // A flag name followed by 0 or 1 is a pair, not a flag.
        let tags = attribute(&reply, "tags");
        assert_eq!(tags.separator.as_deref(), Some(";"));
        assert!(tags.flags.is_empty());
        assert_eq!(tags.other["CASESENSITIVE"], simple("1"));

        let embedding = attribute(&reply, "embedding");
        assert_eq!(embedding.field_type, "VECTOR");
        assert!(matches!(embedding.other["index"], Value::Array(_)));
    }

    #[test]
    fn test_reply_without_index_name_is_an_error() {
        let reply = Value::Array(vec![simple("num_docs"), Value::Int(0)]);
        assert_eq!(
            InfoReply::from_redis_value(reply).unwrap_err().to_string(),
            "Incompatible type - FT.INFO reply has no `index_name` entry"
        );
    }

    #[test]
    fn test_reply_that_is_not_a_map_is_an_error() {
        assert!(
            InfoReply::from_redis_value(Value::Int(1))
                .unwrap_err()
                .to_string()
                .starts_with("Incompatible type - FT.INFO reply: ")
        );
    }

    #[test]
    fn test_attribute_key_without_value_is_an_error() {
        let attribute = Value::Array(vec![
            simple("identifier"),
            simple("title"),
            simple("attribute"),
        ]);
        assert_eq!(
            AttributeInfo::from_redis_value(attribute)
                .unwrap_err()
                .to_string(),
            "Incompatible type - FT.INFO attribute: `attribute` has no value"
        );
    }

    #[test]
    fn test_nested_error_names_the_path_once() {
        let reply = Value::Array(vec![
            simple("index_name"),
            simple("products"),
            simple("index_definition"),
            Value::Array(vec![simple("key_type"), simple("HASH")]),
            simple("num_docs"),
            Value::Int(0),
            simple("attributes"),
            Value::Array(vec![Value::Array(vec![simple("identifier")])]),
        ]);
        assert_eq!(
            InfoReply::from_redis_value(reply).unwrap_err().to_string(),
            "Incompatible type - FT.INFO reply `attributes`: FT.INFO attribute: `identifier` has no value"
        );
    }

    #[test]
    fn test_entry_of_the_wrong_type_is_an_error() {
        let reply = Value::Array(vec![simple("index_name"), Value::Array(vec![])]);
        assert!(
            InfoReply::from_redis_value(reply)
                .unwrap_err()
                .to_string()
                .starts_with("Incompatible type - FT.INFO reply `index_name`: ")
        );
    }
}
