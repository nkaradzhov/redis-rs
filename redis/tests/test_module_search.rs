#![cfg(feature = "search")]

mod support;
use crate::support::*;
use redis::Commands;
use redis::schema;
use redis::search::*;
use redis_test::server::Module;
use redis_test::{run_test_if_version_supported, skip_if_context_does_not_support};
use std::collections::HashMap;

static TEXT_FIELD_NAME: &str = "title";
static NUMERIC_FIELD_NAME: &str = "price";
static TAG_FIELD_NAME: &str = "condition";
static GEO_FIELD_NAME: &str = "location";
static VECTOR_FIELD_NAME: &str = "embedding";
static GEOSHAPE_FIELD_NAME: &str = "area";

/// One modifier applies a single setting to a field (or to the create options) and returns it.
type Modifier<T> = fn(T) -> T;

fn assert_no_index_and_index_missing_exclusivity_for_field(
    result: redis::RedisResult<String>,
    field_name: &str,
) {
    let server_error = redis::ServerError::try_from(result.unwrap_err()).unwrap();
    assert!(server_error.details().is_some_and(|details| {
        details.contains(
            format!("cannot be defined with both `NOINDEX` and `INDEXMISSING` `{field_name}`")
                .as_str(),
        )
    }));
}

fn assert_index_already_exists_error(result: redis::RedisResult<String>) {
    let server_error = redis::ServerError::try_from(result.unwrap_err()).unwrap();
    assert!(
        server_error
            .details()
            .is_some_and(|details| details.contains("already exists"))
    );
}

/// Build a single-field index whose field carries both `NOINDEX` and `INDEXMISSING`,
/// then assert the server rejects it as a conflict.
fn assert_no_index_and_index_missing_conflict<C, T>(con: &mut C, field_name: &str, field: T)
where
    C: redis::ConnectionLike,
    T: Into<FieldDefinition>,
{
    let result = con.ft_create::<_, String>(
        "invalid_index",
        &CreateOptions::new(),
        &SearchSchema::new(field_name, field),
    );
    assert_no_index_and_index_missing_exclusivity_for_field(result, field_name);
}

/// Drive the FT.CREATE modifier matrix shared by the create-options test and every field type.
///
/// It runs these blocks in order:
///   1. each portable modifier on its own,
///   2. the portable modifiers combined cumulatively,
///   3. (Redis only) each Redis-only and mutually-exclusive modifier on its own,
///   4. (Redis only) the Redis-only modifiers added onto the combined base cumulatively,
///   5. (Redis only) each mutually-exclusive modifier added onto the fully combined base.
///
/// valkey-search rejects everything past block 2, so the run stops there when `is_valkey`.
/// `base` builds a fresh value, `create` runs FT.CREATE for one accumulated value, and
/// `on_created` receives every created index name (the clustered tests use it to check
/// propagation).
#[allow(clippy::too_many_arguments)]
fn run_modifier_matrix<C, T>(
    con: &mut C,
    index_prefix: &str,
    base: impl Fn() -> T,
    portable: &[(&str, Modifier<T>)],
    redis_only: &[(&str, Modifier<T>)],
    mutually_exclusive: &[(&str, Modifier<T>)],
    is_valkey: bool,
    mut on_created: impl FnMut(&str),
    create: impl Fn(&mut C, &str, &T) -> redis::RedisResult<String>,
) where
    C: redis::ConnectionLike,
    T: Clone,
{
    // 1. Each portable modifier on a fresh base.
    for (suffix, modifier) in portable {
        let index_name = format!("index_for_{index_prefix}_with_{suffix}");
        assert_eq!(
            create(con, &index_name, &modifier(base())),
            Ok("OK".to_string())
        );
        on_created(&index_name);
    }

    // 2. Portable modifiers combined cumulatively.
    let mut combined = base();
    for (suffix, modifier) in portable {
        let index_name = format!("index_for_{index_prefix}_combined_until_{suffix}");
        combined = modifier(combined);
        assert_eq!(create(con, &index_name, &combined), Ok("OK".to_string()));
        on_created(&index_name);
    }

    // valkey-search rejects everything below, so stop here for it.
    if is_valkey {
        return;
    }

    // 3. Each Redis-only and mutually-exclusive modifier on a fresh base.
    for (suffix, modifier) in redis_only.iter().chain(mutually_exclusive) {
        let index_name = format!("index_for_{index_prefix}_with_{suffix}");
        assert_eq!(
            create(con, &index_name, &modifier(base())),
            Ok("OK".to_string())
        );
        on_created(&index_name);
    }

    // 4. Redis-only modifiers added onto the combined base cumulatively.
    for (suffix, modifier) in redis_only {
        let index_name = format!("index_for_{index_prefix}_combined_until_{suffix}");
        combined = modifier(combined);
        assert_eq!(create(con, &index_name, &combined), Ok("OK".to_string()));
        on_created(&index_name);
    }

    // 5. Each mutually-exclusive modifier added onto the fully combined base.
    for (suffix, modifier) in mutually_exclusive {
        let index_name = format!("index_for_{index_prefix}_all_combined_with_{suffix}");
        assert_eq!(
            create(con, &index_name, &modifier(combined.clone())),
            Ok("OK".to_string())
        );
        on_created(&index_name);
    }
}

// Basic create — Redis and Valkey.

#[test]
fn test_module_search_ft_create_with_an_empty_index_name() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let mut con = ctx.connection();
    let empty_index_name = "";
    let options = CreateOptions::new();
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new()
    };
    // Check that the first call succeeds but the second one fails because the index already exists
    assert_eq!(
        con.ft_create(empty_index_name, &options, &schema),
        Ok("OK".to_string())
    );
    assert_index_already_exists_error(con.ft_create::<_, String>(
        empty_index_name,
        &options,
        &schema,
    ));
}

fn run_simple_ft_create<C, F>(con: &mut C, index_name: &str, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let options = CreateOptions::new();
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new()
    };
    // Check that the first call succeeds but the second one fails because the index already exists
    assert_eq!(
        con.ft_create(index_name, &options, &schema),
        Ok("OK".to_string())
    );
    on_created(index_name);
    assert_index_already_exists_error(con.ft_create::<_, String>(index_name, &options, &schema));
}

#[test]
fn test_module_search_simple_ft_create() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_simple_ft_create(&mut ctx.connection(), "index", |_| {});
}

// FT.CREATE create options and per-field-type schema coverage.

#[test]
fn test_module_search_ft_create_create_options() {
    // Portable options on both servers; the full option matrix (e.g. FILTER,
    // TEMPORARY, MAXTEXTFIELDS) on Redis only, as valkey-search rejects it.
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    let mut con = ctx.connection();
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new()
    };

    // Portable options — accepted by both Redis and valkey-search.
    let portable: Vec<(&'static str, Modifier<CreateOptions>)> = vec![
        ("on_hash", |opts| opts.on(IndexDataType::Hash)),
        ("single_prefix", |opts| opts.prefix("pref1")),
        ("multiple_prefixes", |opts| {
            opts.prefix("pref2").prefix("pref3")
        }),
        ("language", |opts| opts.language(SearchLanguage::English)),
        ("score", |opts| opts.score(1.0)),
        ("no_offsets", |opts| opts.no_offsets()),
        ("single_stopword", |opts| opts.stopword("stopword1")),
        ("multiple_stopwords", |opts| {
            opts.stopword("stopword2").stopword("stopword3")
        }),
        ("skip_initial_scan", |opts| opts.skip_initial_scan()),
    ];

    // Redis-only options.
    let redis_only: Vec<(&'static str, Modifier<CreateOptions>)> = vec![
        ("filter", |opts| opts.filter("@field == \"value\"")),
        ("language_field", |opts| {
            opts.language_field("language_field")
        }),
        ("score_field", |opts| opts.score_field("score_field")),
        ("temporary", |opts| opts.temporary(1)),
        ("no_highlight", |opts| opts.no_highlight()),
        ("no_freqs", |opts| opts.no_freqs()),
    ];

    // `max_text_fields` (MAXTEXTFIELDS) and `no_fields` (NOFIELDS) are mutually exclusive on
    // newer versions of RediSearch, so they shouldn't be combined with each other.
    let mutually_exclusive: Vec<(&'static str, Modifier<CreateOptions>)> = vec![
        ("max_text_fields", |opts| opts.max_text_fields()),
        ("no_fields", |opts| opts.no_fields()),
    ];

    run_modifier_matrix(
        &mut con,
        "options",
        CreateOptions::new,
        &portable,
        &redis_only,
        &mutually_exclusive,
        is_valkey,
        |_| {},
        |con, index_name, options: &CreateOptions| con.ft_create(index_name, options, &schema),
    );
}

/// Returns the ids of all documents in the index, sorted.
fn search_all_ids(con: &mut redis::Connection, index_name: &str) -> Vec<String> {
    let reply: SearchReply<SearchDocumentId> = con
        .ft_search(index_name, "*", &SearchOptions::new().no_content())
        .unwrap();
    let mut ids: Vec<String> = reply.results.into_iter().map(|row| row.id).collect();
    ids.sort();
    ids
}

#[test]
fn test_module_search_ft_create_filter_excludes_documents() {
    // valkey-search rejects FILTER, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    let mut con = ctx.connection();
    let options = CreateOptions::new()
        .on(IndexDataType::Hash)
        .prefix("filtered:")
        .filter("@tenant == \"a\"");
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new()
    };
    assert_eq!(
        con.ft_create("filtered_index", &options, &schema),
        Ok("OK".to_string())
    );

    assert_eq!(
        con.hset_multiple("filtered:1", &[("tenant", "a"), (TEXT_FIELD_NAME, "one")]),
        Ok(())
    );
    assert_eq!(
        con.hset_multiple("filtered:2", &[("tenant", "b"), (TEXT_FIELD_NAME, "two")]),
        Ok(())
    );

    // Only the document matching the filter is indexed.
    assert_eq!(
        search_all_ids(&mut con, "filtered_index"),
        vec!["filtered:1".to_string()]
    );
}

fn run_ft_create_schema_text_field<C, F>(con: &mut C, is_valkey: bool, on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    // Portable modifiers — accepted by both Redis and valkey-search.
    let portable: Vec<(&'static str, Modifier<SchemaTextField>)> = vec![
        ("alias", |field| field.alias("text_alias")),
        ("sortable", |field| field.sortable(Sortable::Yes)),
        ("no_stem", |field| field.no_stem(true)),
        ("weight", |field| field.weight(1.0)),
        ("with_suffix_trie", |field| field.with_suffix_trie(true)),
    ];

    // Redis-only modifiers.
    let redis_only: Vec<(&'static str, Modifier<SchemaTextField>)> = vec![
        ("sortable_unf", |field| field.sortable(Sortable::Unf)),
        ("phonetic", |field| field.phonetic(Phonetic::DmEnglish)),
        ("index_empty", |field| field.index_empty(true)),
    ];

    // Redis-only modifiers that are mutually exclusive.
    let mutually_exclusive: Vec<(&'static str, Modifier<SchemaTextField>)> = vec![
        ("index_missing", |field| field.index_missing(true)),
        ("no_index", |field| field.no_index(true)),
    ];

    run_modifier_matrix(
        con,
        "text_field",
        SchemaTextField::new,
        &portable,
        &redis_only,
        &mutually_exclusive,
        is_valkey,
        on_created,
        |con, index_name, field: &SchemaTextField| {
            con.ft_create(
                index_name,
                &CreateOptions::new(),
                &SearchSchema::new(TEXT_FIELD_NAME, field.clone()),
            )
        },
    );

    // valkey-search never reaches the Redis-only modifiers, so only check the conflict on Redis.
    if !is_valkey {
        assert_no_index_and_index_missing_conflict(
            con,
            TEXT_FIELD_NAME,
            SchemaTextField::new().no_index(true).index_missing(true),
        );
    }
}

#[test]
fn test_module_search_ft_create_schema_text_field() {
    // Portable subset on both servers; the full matrix (e.g. SORTABLE UNF,
    // PHONETIC, INDEXMISSING) on Redis only, as valkey-search rejects it.
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_create_schema_text_field(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_create_schema_tag_field<C, F>(con: &mut C, is_valkey: bool, on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    // Portable modifiers — accepted by both Redis and valkey-search.
    let portable: Vec<(&'static str, Modifier<SchemaTagField>)> = vec![
        ("alias", |field| field.alias("tag_alias")),
        ("sortable", |field| field.sortable(Sortable::Yes)),
        ("separator", |field| field.separator(',')),
        ("case_sensitive", |field| field.case_sensitive(true)),
    ];

    // Redis-only modifiers.
    let redis_only: Vec<(&'static str, Modifier<SchemaTagField>)> = vec![
        ("sortable_unf", |field| field.sortable(Sortable::Unf)),
        ("with_suffix_trie", |field| field.with_suffix_trie(true)),
        ("index_empty", |field| field.index_empty(true)),
    ];

    // Redis-only modifiers that are mutually exclusive.
    let mutually_exclusive: Vec<(&'static str, Modifier<SchemaTagField>)> = vec![
        ("index_missing", |field| field.index_missing(true)),
        ("no_index", |field| field.no_index(true)),
    ];

    run_modifier_matrix(
        con,
        "tag_field",
        SchemaTagField::new,
        &portable,
        &redis_only,
        &mutually_exclusive,
        is_valkey,
        on_created,
        |con, index_name, field: &SchemaTagField| {
            con.ft_create(
                index_name,
                &CreateOptions::new(),
                &SearchSchema::new(TAG_FIELD_NAME, field.clone()),
            )
        },
    );

    // valkey-search never reaches the Redis-only modifiers, so only check the conflict on Redis.
    if !is_valkey {
        assert_no_index_and_index_missing_conflict(
            con,
            TAG_FIELD_NAME,
            SchemaTagField::new().no_index(true).index_missing(true),
        );
    }
}

#[test]
fn test_module_search_ft_create_schema_tag_field() {
    // Portable subset on both servers; the full matrix (e.g. SORTABLE UNF,
    // WITHSUFFIXTRIE, INDEXMISSING) on Redis only, as valkey-search rejects it.
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_create_schema_tag_field(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_create_schema_numeric_field<C, F>(con: &mut C, is_valkey: bool, on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    // Portable modifiers — accepted by both Redis and valkey-search.
    let portable: Vec<(&'static str, Modifier<SchemaNumericField>)> = vec![
        ("alias", |field| field.alias("numeric_alias")),
        ("sortable", |field| field.sortable(Sortable::Yes)),
    ];

    // Redis-only modifiers.
    let redis_only: Vec<(&'static str, Modifier<SchemaNumericField>)> =
        vec![("sortable_unf", |field| field.sortable(Sortable::Unf))];

    // Redis-only modifiers that are mutually exclusive.
    let mutually_exclusive: Vec<(&'static str, Modifier<SchemaNumericField>)> = vec![
        ("index_missing", |field| field.index_missing(true)),
        ("no_index", |field| field.no_index(true)),
    ];

    run_modifier_matrix(
        con,
        "numeric_field",
        SchemaNumericField::new,
        &portable,
        &redis_only,
        &mutually_exclusive,
        is_valkey,
        on_created,
        |con, index_name, field: &SchemaNumericField| {
            con.ft_create(
                index_name,
                &CreateOptions::new(),
                &SearchSchema::new(NUMERIC_FIELD_NAME, field.clone()),
            )
        },
    );

    // valkey-search never reaches the Redis-only modifiers, so only check the conflict on Redis.
    if !is_valkey {
        assert_no_index_and_index_missing_conflict(
            con,
            NUMERIC_FIELD_NAME,
            SchemaNumericField::new().no_index(true).index_missing(true),
        );
    }
}

#[test]
fn test_module_search_ft_create_schema_numeric_field() {
    // Portable subset on both servers; the full matrix (e.g. SORTABLE UNF,
    // INDEXMISSING) on Redis only, as valkey-search rejects it.
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_create_schema_numeric_field(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_create_schema_geo_field<C, F>(con: &mut C, on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    // GEO is Redis-only, so every modifier runs on Redis (`is_valkey` is always false here).
    let field_modifiers: Vec<(&'static str, Modifier<SchemaGeoField>)> = vec![
        ("alias", |field| field.alias("geo_alias")),
        ("sortable", |field| field.sortable(Sortable::Yes)),
        ("sortable_unf", |field| field.sortable(Sortable::Unf)),
    ];

    // Modifiers that are mutually exclusive.
    let mutually_exclusive: Vec<(&'static str, Modifier<SchemaGeoField>)> = vec![
        ("index_missing", |field| field.index_missing(true)),
        ("no_index", |field| field.no_index(true)),
    ];

    run_modifier_matrix(
        con,
        "geo_field",
        SchemaGeoField::new,
        &field_modifiers,
        &[],
        &mutually_exclusive,
        false,
        on_created,
        |con, index_name, field: &SchemaGeoField| {
            con.ft_create(
                index_name,
                &CreateOptions::new(),
                &SearchSchema::new(GEO_FIELD_NAME, field.clone()),
            )
        },
    );

    assert_no_index_and_index_missing_conflict(
        con,
        GEO_FIELD_NAME,
        SchemaGeoField::new().no_index(true).index_missing(true),
    );
}

#[test]
fn test_module_search_ft_create_schema_geo_field() {
    // Redis-only: valkey-search has no GEO field type.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_create_schema_geo_field(&mut ctx.connection(), |_| {});
}

type VectorFieldModifier = fn(VectorField) -> VectorField;

fn run_ft_create_schema_flat_vector_field<C, F>(con: &mut C, is_valkey: bool, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    const DIM: u32 = 128;

    type FlatVectorFieldBuilderModifier = fn(FlatVectorFieldBuilder) -> FlatVectorFieldBuilder;
    // FLAT-specific builder modifiers (applied before .build())
    let builder_modifiers: Vec<(&'static str, FlatVectorFieldBuilderModifier)> =
        vec![("block_size", |builder| builder.block_size(1000))];

    // INDEXMISSING is Redis-only. Alias works on both servers.
    let mut field_modifiers: Vec<(&'static str, VectorFieldModifier)> =
        vec![("alias", |field| field.alias("vector_alias"))];
    if !is_valkey {
        field_modifiers.push(("index_missing", |field| field.index_missing(true)));
    }

    // Valkey Search supports FLOAT32 only.
    let mut vector_types = vec![("float32", VectorType::Float32)];
    if !is_valkey {
        vector_types.extend([
            ("float64", VectorType::Float64),
            ("bfloat16", VectorType::BFloat16),
            ("float16", VectorType::Float16),
            ("int8", VectorType::Int8),
            ("uint8", VectorType::UInt8),
        ]);
    }
    for (vector_type_name, vector_type) in vector_types {
        // For each distance metric
        for (distance_metric_name, distance_metric) in [
            ("l2", DistanceMetric::L2),
            ("ip", DistanceMetric::IP),
            ("cosine", DistanceMetric::Cosine),
        ] {
            let base_name = format!("idx_flat_{vector_type_name}_{distance_metric_name}");

            // 1. Test each builder modifier individually
            for (builder_suffix, builder_modifier) in &builder_modifiers {
                let index_name = format!("{base_name}_builder_{builder_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => builder_modifier(VectorField::flat(vector_type, DIM, distance_metric)).build()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 2. Test each common field modifier individually
            for (field_suffix, field_modifier) in &field_modifiers {
                let index_name = format!("{base_name}_field_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => field_modifier(VectorField::flat(vector_type, DIM, distance_metric).build())
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 3. Test all builder modifiers combined progressively
            let mut combined_builder = VectorField::flat(vector_type, DIM, distance_metric);
            for (builder_suffix, builder_modifier) in &builder_modifiers {
                combined_builder = builder_modifier(combined_builder);
                let index_name = format!("{base_name}_builders_until_{builder_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => combined_builder.clone().build()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 4. Test all builder modifiers + each field modifier
            for (field_suffix, field_modifier) in &field_modifiers {
                let index_name = format!("{base_name}_all_builders_with_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => field_modifier(combined_builder.clone().build())
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 5. Test all builder modifiers + all field modifiers combined progressively
            let mut combined_field = combined_builder.build();
            for (field_suffix, field_modifier) in &field_modifiers {
                combined_field = field_modifier(combined_field);
                let index_name = format!("{base_name}_all_builders_fields_until_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => combined_field.clone()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }
        }
    }
}

#[test]
fn test_module_search_ft_create_schema_flat_vector_field() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_create_schema_flat_vector_field(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_create_schema_hnsw_vector_field<C, F>(con: &mut C, is_valkey: bool, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    const DIM: u32 = 128;

    type HnswVectorFieldBuilderModifier = fn(HnswVectorFieldBuilder) -> HnswVectorFieldBuilder;
    // HNSW-specific builder modifiers (applied before .build())
    // EPSILON is Redis-only. The other options work on both servers.
    let mut builder_modifiers: Vec<(&'static str, HnswVectorFieldBuilderModifier)> = vec![
        ("m", |builder| builder.m(16)),
        ("ef_construction", |builder| builder.ef_construction(200)),
        ("ef_runtime", |builder| builder.ef_runtime(20)),
    ];
    if !is_valkey {
        builder_modifiers.push(("epsilon", |builder| builder.epsilon(0.01)));
    }

    // INDEXMISSING is Redis-only. Alias works on both servers.
    let mut field_modifiers: Vec<(&'static str, VectorFieldModifier)> =
        vec![("alias", |field| field.alias("vector_alias"))];
    if !is_valkey {
        field_modifiers.push(("index_missing", |field| field.index_missing(true)));
    }

    // Valkey Search supports FLOAT32 only.
    let mut vector_types = vec![("float32", VectorType::Float32)];
    if !is_valkey {
        vector_types.extend([
            ("float64", VectorType::Float64),
            ("bfloat16", VectorType::BFloat16),
            ("float16", VectorType::Float16),
            ("int8", VectorType::Int8),
            ("uint8", VectorType::UInt8),
        ]);
    }
    for (vector_type_name, vector_type) in vector_types {
        // For each distance metric
        for (distance_metric_name, distance_metric) in [
            ("l2", DistanceMetric::L2),
            ("ip", DistanceMetric::IP),
            ("cosine", DistanceMetric::Cosine),
        ] {
            let base_name = format!("idx_hnsw_{vector_type_name}_{distance_metric_name}");

            // 1. Test each builder modifier individually
            for (builder_suffix, builder_modifier) in &builder_modifiers {
                let index_name = format!("{base_name}_builder_{builder_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => builder_modifier(VectorField::hnsw(vector_type, DIM, distance_metric)).build()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 2. Test each common field modifier individually
            for (field_suffix, field_modifier) in &field_modifiers {
                let index_name = format!("{base_name}_field_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => field_modifier(VectorField::hnsw(vector_type, DIM, distance_metric).build())
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 3. Test all builder modifiers combined progressively
            let mut combined_builder = VectorField::hnsw(vector_type, DIM, distance_metric);
            for (builder_suffix, builder_modifier) in &builder_modifiers {
                combined_builder = builder_modifier(combined_builder);
                let index_name = format!("{base_name}_builders_until_{builder_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => combined_builder.clone().build()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 4. Test all builder modifiers + each field modifier
            for (field_suffix, field_modifier) in &field_modifiers {
                let index_name = format!("{base_name}_all_builders_with_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => field_modifier(combined_builder.clone().build())
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }

            // 5. Test all builder modifiers + all field modifiers combined progressively
            let mut combined_field = combined_builder.build();
            for (field_suffix, field_modifier) in &field_modifiers {
                combined_field = field_modifier(combined_field);
                let index_name = format!("{base_name}_all_builders_fields_until_{field_suffix}");
                let schema = schema! {
                    VECTOR_FIELD_NAME => combined_field.clone()
                };
                assert_eq!(
                    con.ft_create(&index_name, &CreateOptions::new(), &schema),
                    Ok("OK".to_string())
                );
                on_created(&index_name);
            }
        }
    }
}

#[test]
fn test_module_search_ft_create_schema_hnsw_vector_field() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_create_schema_hnsw_vector_field(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_create_schema_vamana_vector_field<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    const DIM: u32 = 128;

    // Common field modifiers (applied after .build()) - not mutually exclusive
    let field_modifiers: Vec<(&'static str, VectorFieldModifier)> = vec![
        ("alias", |field| field.alias("vector_alias")),
        ("index_missing", |field| field.index_missing(true)),
    ];

    // All compression types
    let compression_types: Vec<(&'static str, CompressionType)> = vec![
        ("lvq4", CompressionType::LVQ4),
        ("lvq8", CompressionType::LVQ8),
        ("lvq4x4", CompressionType::LVQ4x4),
        ("lvq4x8", CompressionType::LVQ4x8),
        ("leanvec4x8", CompressionType::LeanVec4x8),
        ("leanvec8x8", CompressionType::LeanVec8x8),
    ];

    // Note: VAMANA only supports float types (Float16, Float32)
    // Uses VamanaVectorType for compile-time type safety
    for (vector_type_name, vector_type) in [
        ("float16", VamanaVectorType::Float16),
        ("float32", VamanaVectorType::Float32),
    ] {
        // For each distance metric
        for (distance_metric_name, distance_metric) in [
            ("l2", DistanceMetric::L2),
            ("ip", DistanceMetric::IP),
            ("cosine", DistanceMetric::Cosine),
        ] {
            // For each compression type
            for (compression_name, compression_type) in &compression_types {
                let base_name = format!(
                    "idx_vamana_{vector_type_name}_{distance_metric_name}_{compression_name}"
                );

                // Build the list of builder modifiers based on compression type.
                // training_threshold needs a compression type and reduce needs LeanVec4x8 or
                // LeanVec8x8, so their modifiers set compression too.
                let is_leanvec = matches!(
                    compression_type,
                    CompressionType::LeanVec4x8 | CompressionType::LeanVec8x8
                );

                type VamanaVectorFieldBuilderModifier =
                    Box<dyn Fn(VamanaVectorFieldBuilder) -> VamanaVectorFieldBuilder>;
                let builder_modifiers: Vec<(&'static str, VamanaVectorFieldBuilderModifier)> = {
                    let compression = *compression_type;
                    let mut modifiers: Vec<(&'static str, VamanaVectorFieldBuilderModifier)> = vec![
                        (
                            "compression",
                            Box::new(move |builder| builder.compression(compression)),
                        ),
                        (
                            "construction_window_size",
                            Box::new(|builder| builder.construction_window_size(300)),
                        ),
                        (
                            "graph_max_degree",
                            Box::new(|builder| builder.graph_max_degree(128)),
                        ),
                        (
                            "search_window_size",
                            Box::new(|builder| builder.search_window_size(20)),
                        ),
                        ("epsilon", Box::new(|builder| builder.epsilon(0.02))),
                        (
                            "training_threshold",
                            Box::new(move |builder| {
                                builder.compression(compression).training_threshold(2048)
                            }),
                        ),
                    ];

                    if is_leanvec {
                        modifiers.push((
                            "reduce",
                            Box::new(move |builder| builder.compression(compression).reduce(64)),
                        ));
                    }

                    modifiers
                };

                // 1. Test each builder modifier individually
                for (builder_suffix, builder_modifier) in &builder_modifiers {
                    let index_name = format!("{base_name}_builder_{builder_suffix}");
                    let schema = schema! {
                        VECTOR_FIELD_NAME => builder_modifier(VectorField::vamana(vector_type, DIM, distance_metric)).build()
                    };
                    assert_eq!(
                        con.ft_create(&index_name, &CreateOptions::new(), &schema),
                        Ok("OK".to_string())
                    );
                    on_created(&index_name);
                }

                // 2. Test each common field modifier individually
                for (field_suffix, field_modifier) in &field_modifiers {
                    let index_name = format!("{base_name}_field_{field_suffix}");
                    let schema = schema! {
                        VECTOR_FIELD_NAME => field_modifier(VectorField::vamana(vector_type, DIM, distance_metric).build())
                    };
                    assert_eq!(
                        con.ft_create(&index_name, &CreateOptions::new(), &schema),
                        Ok("OK".to_string())
                    );
                    on_created(&index_name);
                }

                // 3. Test all builder modifiers combined progressively
                let mut combined_builder = VectorField::vamana(vector_type, DIM, distance_metric);
                for (builder_suffix, builder_modifier) in &builder_modifiers {
                    combined_builder = builder_modifier(combined_builder);
                    let index_name = format!("{base_name}_builders_until_{builder_suffix}");
                    let schema = schema! {
                        VECTOR_FIELD_NAME => combined_builder.clone().build()
                    };
                    assert_eq!(
                        con.ft_create(&index_name, &CreateOptions::new(), &schema),
                        Ok("OK".to_string())
                    );
                    on_created(&index_name);
                }

                // 4. Test all builder modifiers + each field modifier
                for (field_suffix, field_modifier) in &field_modifiers {
                    let index_name = format!("{base_name}_all_builders_with_{field_suffix}");
                    let schema = schema! {
                        VECTOR_FIELD_NAME => field_modifier(combined_builder.clone().build())
                    };
                    assert_eq!(
                        con.ft_create(&index_name, &CreateOptions::new(), &schema),
                        Ok("OK".to_string())
                    );
                    on_created(&index_name);
                }

                // 5. Test all builder modifiers + all field modifiers combined progressively
                let mut combined_field = combined_builder.build();
                for (field_suffix, field_modifier) in &field_modifiers {
                    combined_field = field_modifier(combined_field);
                    let index_name =
                        format!("{base_name}_all_builders_fields_until_{field_suffix}");
                    let schema = schema! {
                        VECTOR_FIELD_NAME => combined_field.clone()
                    };
                    assert_eq!(
                        con.ft_create(&index_name, &CreateOptions::new(), &schema),
                        Ok("OK".to_string())
                    );
                    on_created(&index_name);
                }
            }
        }
    }

    // The builder sends the conditional parameters as given, so the server rejects them
    // when their compression type is missing.
    for (name, builder) in [
        (
            "training_threshold_without_compression",
            VectorField::vamana(VamanaVectorType::Float32, DIM, DistanceMetric::L2)
                .training_threshold(2048),
        ),
        (
            "reduce_without_leanvec",
            VectorField::vamana(VamanaVectorType::Float32, DIM, DistanceMetric::L2)
                .compression(CompressionType::LVQ8)
                .reduce(64),
        ),
    ] {
        let result = con.ft_create::<_, String>(
            format!("idx_vamana_invalid_{name}"),
            &CreateOptions::new(),
            &schema! { VECTOR_FIELD_NAME => builder.build() },
        );
        let server_error = redis::ServerError::try_from(result.unwrap_err()).unwrap();
        assert!(
            server_error
                .details()
                .is_some_and(|details| details.contains("irrelevant")),
            "{name}: {server_error:?}"
        );
    }
}

#[test]
fn test_module_search_ft_create_schema_vamana_vector_field() {
    // Redis-only: valkey-search has no SVS-VAMANA algorithm. The algorithm was introduced in Redis 8.2.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_2, &[Module::Search]);
    run_ft_create_schema_vamana_vector_field(&mut ctx.connection(), |_| {});
}

fn run_ft_create_schema_geoshape_field<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    // GEOSHAPE is Redis-only, so every modifier runs on Redis (`is_valkey` is always false here).
    let field_modifiers: Vec<(&'static str, Modifier<SchemaGeoShapeField>)> =
        vec![("alias", |field| field.alias("geo_shape_alias"))];

    // Modifiers that are mutually exclusive.
    let mutually_exclusive: Vec<(&'static str, Modifier<SchemaGeoShapeField>)> = vec![
        ("index_missing", |field| field.index_missing(true)),
        ("no_index", |field| field.no_index(true)),
    ];

    // Every index needs a coordinate system, so run the whole matrix once per system.
    for coord_system in &[CoordSystem::Spherical, CoordSystem::Flat] {
        let index_prefix = format!("geoshape_{coord_system:?}_field");
        run_modifier_matrix(
            con,
            &index_prefix,
            || SchemaGeoShapeField::new().coord_system(coord_system.clone()),
            &field_modifiers,
            &[],
            &mutually_exclusive,
            false,
            &mut on_created,
            |con, index_name, field: &SchemaGeoShapeField| {
                con.ft_create(
                    index_name,
                    &CreateOptions::new(),
                    &SearchSchema::new(GEOSHAPE_FIELD_NAME, field.clone()),
                )
            },
        );

        assert_no_index_and_index_missing_conflict(
            con,
            GEOSHAPE_FIELD_NAME,
            SchemaGeoShapeField::new()
                .coord_system(coord_system.clone())
                .no_index(true)
                .index_missing(true),
        );
    }
}

#[test]
fn test_module_search_ft_create_schema_geoshape_field() {
    // Redis-only: valkey-search has no GEOSHAPE field type.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_create_schema_geoshape_field(&mut ctx.connection(), |_| {});
}

// FT.INFO

fn run_ft_info<C, F>(con: &mut C, is_valkey: bool, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let index_name = "info_index";
    let options = CreateOptions::new().on(IndexDataType::Hash).prefix("info:");
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new().sortable(Sortable::Yes),
        TAG_FIELD_NAME => SchemaTagField::new().separator(';'),
        NUMERIC_FIELD_NAME => SchemaNumericField::new(),
    };
    assert_eq!(
        con.ft_create(index_name, &options, &schema),
        Ok("OK".to_string())
    );
    on_created(index_name);

    let info: InfoReply = con.ft_info(index_name).unwrap();
    assert_eq!(info.index_name, index_name);
    assert_eq!(info.index_definition.key_type, "HASH");
    assert_eq!(info.index_definition.prefixes, vec!["info:"]);
    assert_eq!(info.num_docs, 0);

    let mut attributes: Vec<(&str, &str, &str)> = info
        .attributes
        .iter()
        .map(|attribute| {
            (
                attribute.identifier.as_str(),
                attribute.attribute.as_str(),
                attribute.field_type.as_str(),
            )
        })
        .collect();
    attributes.sort();
    assert_eq!(
        attributes,
        vec![
            (TAG_FIELD_NAME, TAG_FIELD_NAME, "TAG"),
            (NUMERIC_FIELD_NAME, NUMERIC_FIELD_NAME, "NUMERIC"),
            (TEXT_FIELD_NAME, TEXT_FIELD_NAME, "TEXT"),
        ]
    );

    let tag = info
        .attributes
        .iter()
        .find(|attribute| attribute.attribute == TAG_FIELD_NAME)
        .unwrap();
    assert_eq!(tag.separator.as_deref(), Some(";"));

    // valkey-search reports no attribute flags.
    if !is_valkey {
        let text = info
            .attributes
            .iter()
            .find(|attribute| attribute.attribute == TEXT_FIELD_NAME)
            .unwrap();
        assert_eq!(text.flags, vec!["SORTABLE"]);
    }
}

#[test]
fn test_module_search_ft_info() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_info(&mut ctx.connection(), is_valkey, |_| {});
}

/// Returns the code and the details of a server error as one string, as the server sent them.
fn server_error_message(error: redis::RedisError) -> String {
    let server_error = redis::ServerError::try_from(error).unwrap();
    format!(
        "{} {}",
        server_error.code(),
        server_error.details().unwrap_or_default()
    )
}

fn run_ft_info_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con.ft_info::<_, InfoReply>("missing_index").unwrap_err();
    let message = server_error_message(error);
    // Each server, and older Redis versions, word the error differently.
    assert!(
        [
            "missing_index: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
            "Index with name 'missing_index' not found in database 0",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_info_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_info_of_a_missing_index(&mut ctx.connection());
}

// FT.SEARCH

static PRODUCTS_INDEX: &str = "products";
/// Matches every document of the products index. valkey-search has no `*` query.
static ALL_PRODUCTS_QUERY: &str = "@price:[0 +inf]";

fn wait_until_indexed<C: redis::ConnectionLike>(con: &mut C, index_name: &str) {
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let info: InfoReply = con.ft_info(index_name).unwrap();
        // valkey-search reports the scan of the existing keys under its own name.
        let backfill_done = info
            .other
            .get("backfill_in_progress")
            .is_some_and(|value| redis::from_redis_value_ref::<u64>(value) == Ok(0));
        if info.percent_indexed == Some(1.0) || info.indexing == Some(0) || backfill_done {
            return;
        }
        if std::time::Instant::now() >= deadline {
            panic!("index {index_name:?} never finished indexing within {TIMEOUT:?}: {info:?}");
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn vector(components: [f32; 2]) -> Vec<u8> {
    components
        .iter()
        .flat_map(|component| component.to_le_bytes())
        .collect()
}

/// Creates the products index and adds three documents to it.
///
/// `sync` runs after the index is created and again after the documents are added. A cluster
/// test uses it to wait on every primary.
fn create_products_index<C, F>(con: &mut C, mut sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let options = CreateOptions::new()
        .on(IndexDataType::Hash)
        .prefix("product:");
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new(),
        TAG_FIELD_NAME => SchemaTagField::new(),
        NUMERIC_FIELD_NAME => SchemaNumericField::new(),
        VECTOR_FIELD_NAME => VectorField::flat(VectorType::Float32, 2, DistanceMetric::L2).build(),
    };
    assert_eq!(
        con.ft_create(PRODUCTS_INDEX, &options, &schema),
        Ok("OK".to_string())
    );
    sync(PRODUCTS_INDEX);

    for (key, title, condition, price, embedding) in [
        ("product:1", "running shoes", "new", "80", [1.0, 0.0]),
        ("product:2", "leather boots", "used", "120", [3.0, 0.0]),
        ("product:3", "wool hat", "new", "25", [0.0, 0.0]),
    ] {
        let fields = [
            (TEXT_FIELD_NAME, title.as_bytes().to_vec()),
            (TAG_FIELD_NAME, condition.as_bytes().to_vec()),
            (NUMERIC_FIELD_NAME, price.as_bytes().to_vec()),
            (VECTOR_FIELD_NAME, vector(embedding)),
        ];
        assert_eq!(con.hset_multiple(key, &fields), Ok(()));
    }
    sync(PRODUCTS_INDEX);
    wait_until_indexed(con, PRODUCTS_INDEX);
}

fn field(fields: &HashMap<String, redis::Value>, name: &str) -> String {
    redis::from_redis_value_ref(&fields[name]).unwrap()
}

fn run_ft_search_without_options<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let mut reply: SearchReply = con
        .ft_search(PRODUCTS_INDEX, ALL_PRODUCTS_QUERY, &SearchOptions::new())
        .unwrap();
    assert_eq!(reply.total_results, 3);
    reply.results.sort_by(|a, b| a.id.cmp(&b.id));
    let rows: Vec<(&str, String, String, String)> = reply
        .results
        .iter()
        .map(|row| {
            (
                row.id.as_str(),
                field(&row.fields, TEXT_FIELD_NAME),
                field(&row.fields, TAG_FIELD_NAME),
                field(&row.fields, NUMERIC_FIELD_NAME),
            )
        })
        .collect();
    let row = |id, title: &str, condition: &str, price: &str| {
        (
            id,
            title.to_string(),
            condition.to_string(),
            price.to_string(),
        )
    };
    assert_eq!(
        rows,
        vec![
            row("product:1", "running shoes", "new", "80"),
            row("product:2", "leather boots", "used", "120"),
            row("product:3", "wool hat", "new", "25"),
        ]
    );
}

#[test]
fn test_module_search_ft_search_without_options() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_search_without_options(&mut ctx.connection(), |_| {});
}

fn run_ft_search_with_return_sort_and_limit<C, F>(con: &mut C, is_valkey: bool, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let mut options = SearchOptions::new()
        .return_fields(&[TEXT_FIELD_NAME, NUMERIC_FIELD_NAME])
        .limit(0, 2);
    // valkey-search accepts SORTBY but does not sort by it.
    if !is_valkey {
        options = options.sort_by(NUMERIC_FIELD_NAME, SortOrder::Descending);
    }
    let reply: SearchReply = con
        .ft_search(PRODUCTS_INDEX, ALL_PRODUCTS_QUERY, &options)
        .unwrap();
    assert_eq!(reply.total_results, 3);
    assert_eq!(reply.results.len(), 2);
    for row in &reply.results {
        let mut names: Vec<&str> = row.fields.keys().map(String::as_str).collect();
        names.sort();
        assert_eq!(names, vec![NUMERIC_FIELD_NAME, TEXT_FIELD_NAME]);
    }
    if !is_valkey {
        let rows: Vec<(&str, String)> = reply
            .results
            .iter()
            .map(|row| (row.id.as_str(), field(&row.fields, TEXT_FIELD_NAME)))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("product:2", "leather boots".to_string()),
                ("product:1", "running shoes".to_string()),
            ]
        );
    }
}

#[test]
fn test_module_search_ft_search_with_return_sort_and_limit() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_search_with_return_sort_and_limit(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_search_knn_with_a_vector_parameter<C, F>(con: &mut C, is_valkey: bool, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let mut options = SearchOptions::new()
        .return_fields("distance")
        .param("blob", vector([0.0, 0.0]))
        .dialect(2);
    // valkey-search returns the nearest documents first and cannot sort by the distance.
    // Redis needs SORTBY to do so.
    if !is_valkey {
        options = options.sort_by("distance", SortOrder::Ascending);
    }
    let query = format!("*=>[KNN 3 @{VECTOR_FIELD_NAME} $blob AS distance]");
    let reply: SearchReply = con.ft_search(PRODUCTS_INDEX, query, &options).unwrap();
    assert_eq!(reply.total_results, 3);
    let rows: Vec<(&str, f64)> = reply
        .results
        .iter()
        .map(|row| {
            let distance = redis::from_redis_value_ref(&row.fields["distance"]).unwrap();
            (row.id.as_str(), distance)
        })
        .collect();
    assert_eq!(
        rows,
        vec![("product:3", 0.0), ("product:1", 1.0), ("product:2", 9.0)]
    );
}

#[test]
fn test_module_search_ft_search_knn_with_a_vector_parameter() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
    run_ft_search_knn_with_a_vector_parameter(&mut ctx.connection(), is_valkey, |_| {});
}

fn run_ft_search_with_a_syntax_error<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let error = con
        .ft_search::<_, _, SearchReply>(PRODUCTS_INDEX, "@title:(shoes", &SearchOptions::new())
        .unwrap_err();
    let message = server_error_message(error);
    // Each server, and older Redis versions, word the error differently.
    assert!(
        [
            "Syntax error at offset 8 near shoes",
            "SEARCH_SYNTAX Syntax error at offset 8 near shoes",
            "Invalid filter expression: `@title:(shoes`. Invalid Query Syntax",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_search_with_a_syntax_error() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_search_with_a_syntax_error(&mut ctx.connection(), |_| {});
}

fn run_ft_search_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_search::<_, _, SearchReply>("missing_index", "shoes", &SearchOptions::new())
        .unwrap_err();
    let message = server_error_message(error);
    // Each server, and older Redis versions, word the error differently.
    assert!(
        [
            "No such index missing_index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
            "Index with name 'missing_index' not found in database 0",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_search_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_search_of_a_missing_index(&mut ctx.connection());
}

fn run_ft_search_with_scores<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);
    let options = SearchOptions::new().with_scores();

    let reply: SearchReply<ScoredSearchDocument> = con
        .ft_search(PRODUCTS_INDEX, "@title:shoes", &options)
        .unwrap();
    assert_eq!(reply.total_results, 1);
    assert_eq!(reply.results[0].id, "product:1");
    assert!(reply.results[0].score > 0.0);
    assert_eq!(
        field(&reply.results[0].fields, TEXT_FIELD_NAME),
        "running shoes"
    );

    // The default row type does not match a reply with scores.
    let error = con
        .ft_search::<_, _, SearchReply>(PRODUCTS_INDEX, "@title:shoes", &options)
        .unwrap_err();
    assert_eq!(error.kind(), redis::ErrorKind::Parse);
    // RESP2 sends the score where the row type expects the fields, and the error quotes the
    // score. RESP3 names the score.
    let detail = error.detail().unwrap();
    assert!(
        detail.starts_with("FT.SEARCH result `fields`: \"Response type not map compatible\"")
            || detail == "FT.SEARCH result has a `score` entry, which the row type does not read",
        "unexpected error: {error}"
    );
}

#[test]
fn test_module_search_ft_search_with_scores() {
    // valkey-search rejects WITHSCORES, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_search_with_scores(&mut ctx.connection(), |_| {});
}

// FT.AGGREGATE

fn run_ft_aggregate_group_and_sum<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let condition = format!("@{TAG_FIELD_NAME}");
    let price = format!("@{NUMERIC_FIELD_NAME}");
    let options = AggregateOptions::new()
        .load(&[&condition, &price])
        .group_by(
            AggregateGroupBy::new(&condition)
                .reduce(AggregateReducer::sum(&price).alias("total"))
                .reduce(AggregateReducer::count().alias("count")),
        )
        .sort_by(AggregateSortBy::new().property("@total", SortOrder::Descending));
    let reply: AggregateReply = con
        .ft_aggregate(PRODUCTS_INDEX, ALL_PRODUCTS_QUERY, &options)
        .unwrap();
    let rows: Vec<(String, f64, u64)> = reply
        .rows
        .iter()
        .map(|row| {
            (
                field(row, TAG_FIELD_NAME),
                redis::from_redis_value_ref(&row["total"]).unwrap(),
                redis::from_redis_value_ref(&row["count"]).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("used".to_string(), 120.0, 1),
            ("new".to_string(), 105.0, 2)
        ]
    );
}

#[test]
fn test_module_search_ft_aggregate_group_and_sum() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_aggregate_group_and_sum(&mut ctx.connection(), |_| {});
}

fn run_ft_aggregate_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_aggregate::<_, _, AggregateReply>("missing_index", "shoes", &AggregateOptions::new())
        .unwrap_err();
    let message = server_error_message(error);
    // Each server, and older Redis versions, word the error differently.
    assert!(
        [
            "No such index missing_index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
            "Index with name 'missing_index' not found in database 0",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_aggregate_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_aggregate_of_a_missing_index(&mut ctx.connection());
}

// FT.AGGREGATE ... WITHCURSOR, FT.CURSOR READ and FT.CURSOR DEL

fn open_price_cursor<C: redis::ConnectionLike>(con: &mut C) -> CursorReply {
    let options = AggregateOptions::new().load(format!("@{NUMERIC_FIELD_NAME}"));
    con.ft_aggregate_with_cursor(
        PRODUCTS_INDEX,
        ALL_PRODUCTS_QUERY,
        &options,
        &CursorOptions::new().count(1),
    )
    .unwrap()
}

fn run_ft_cursor_read_to_the_end<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let mut page = open_price_cursor(con);
    let mut rows = page.results.rows;
    while page.cursor_id != 0 {
        page = con
            .ft_cursor_read(PRODUCTS_INDEX, page.cursor_id, &CursorReadOptions::new())
            .unwrap();
        rows.extend(page.results.rows);
    }
    let mut prices: Vec<u64> = rows
        .iter()
        .map(|row| redis::from_redis_value_ref(&row[NUMERIC_FIELD_NAME]).unwrap())
        .collect();
    prices.sort();
    assert_eq!(prices, vec![25, 80, 120]);
}

#[test]
fn test_module_search_ft_cursor_read_to_the_end() {
    // The valkey-search version under test has no cursors, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_cursor_read_to_the_end(&mut ctx.connection(), |_| {});
}

fn run_ft_cursor_del<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let cursor_id = open_price_cursor(con).cursor_id;
    assert_ne!(cursor_id, 0);
    assert_eq!(con.ft_cursor_del(PRODUCTS_INDEX, cursor_id), Ok(()));

    let error = con
        .ft_cursor_read::<_, CursorReply>(PRODUCTS_INDEX, cursor_id, &CursorReadOptions::new())
        .unwrap_err();
    assert_eq!(
        server_error_message(error),
        format!("Cursor not found, id: {cursor_id}")
    );
}

#[test]
fn test_module_search_ft_cursor_del() {
    // The valkey-search version under test has no cursors, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_cursor_del(&mut ctx.connection(), |_| {});
}

fn run_ft_explain<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);
    let query = "@title:shoes @price:[10 100]";
    let options = ExplainOptions::new().dialect(2);

    let plan: String = con.ft_explain(PRODUCTS_INDEX, query, &options).unwrap();
    for part in ["INTERSECT", "@title:shoes", "@price"] {
        assert!(plan.contains(part), "no {part} in the plan: {plan}");
    }

    let lines: Vec<String> = con.ft_explaincli(PRODUCTS_INDEX, query, &options).unwrap();
    assert!(
        lines.len() > 1,
        "the plan is not split into lines: {lines:?}"
    );
    for part in ["INTERSECT", "@title:shoes", "@price"] {
        assert!(
            lines.iter().any(|line| line.contains(part)),
            "no {part} in the plan: {lines:?}"
        );
    }
}

#[test]
fn test_module_search_ft_explain() {
    // The valkey-search version under test has no FT.EXPLAIN, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_explain(&mut ctx.connection(), |_| {});
}

fn run_ft_explain_with_a_syntax_error<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);
    let options = ExplainOptions::new();
    // Older Redis versions word the error without the error code.
    let expected = [
        "Syntax error at offset 8 near shoes",
        "SEARCH_SYNTAX Syntax error at offset 8 near shoes",
    ];

    let error = con
        .ft_explain::<_, _, String>(PRODUCTS_INDEX, "@title:(shoes", &options)
        .unwrap_err();
    let message = server_error_message(error);
    assert!(
        expected.contains(&message.as_str()),
        "unexpected error: {message}"
    );

    let error = con
        .ft_explaincli::<_, _, Vec<String>>(PRODUCTS_INDEX, "@title:(shoes", &options)
        .unwrap_err();
    let message = server_error_message(error);
    assert!(
        expected.contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_explain_with_a_syntax_error() {
    // The valkey-search version under test has no FT.EXPLAIN, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_explain_with_a_syntax_error(&mut ctx.connection(), |_| {});
}

fn run_ft_profile_search<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let reply: ProfileReply<SearchReply<SearchDocumentId>> = con
        .ft_profile_search(
            PRODUCTS_INDEX,
            &ProfileOptions::new().limited(),
            ALL_PRODUCTS_QUERY,
            &SearchOptions::new().no_content(),
        )
        .unwrap();

    assert_eq!(reply.results.total_results, 3);
    let mut ids: Vec<_> = reply.results.results.iter().map(|row| &row.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["product:1", "product:2", "product:3"]);
    assert!(!reply.shards.is_empty());
    for shard in &reply.shards {
        assert!(shard.warnings.is_empty(), "{:?}", shard.warnings);
        assert!(shard.iterators_profile.is_some());
        assert!(shard.result_processors_profile.is_some());
    }
}

#[test]
fn test_module_search_ft_profile_search() {
    // The valkey-search version under test has no FT.PROFILE, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_profile_search(&mut ctx.connection(), |_| {});
}

fn run_ft_profile_aggregate<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let options = AggregateOptions::new()
        .group_by(AggregateGroupBy::new("@condition").reduce(AggregateReducer::count()));
    let reply: ProfileReply<AggregateReply> = con
        .ft_profile_aggregate(
            PRODUCTS_INDEX,
            &ProfileOptions::new(),
            ALL_PRODUCTS_QUERY,
            &options,
        )
        .unwrap();

    let mut conditions: Vec<String> = reply
        .results
        .rows
        .iter()
        .map(|row| redis::from_redis_value_ref(&row["condition"]).unwrap())
        .collect();
    conditions.sort_unstable();
    assert_eq!(conditions, ["new", "used"]);
    assert!(!reply.shards.is_empty());
    for shard in &reply.shards {
        assert!(shard.warnings.is_empty(), "{:?}", shard.warnings);
        assert!(shard.result_processors_profile.is_some());
    }
}

#[test]
fn test_module_search_ft_profile_aggregate() {
    // The valkey-search version under test has no FT.PROFILE, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_profile_aggregate(&mut ctx.connection(), |_| {});
}

fn run_ft_profile_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_profile_aggregate::<_, _, ProfileReply<AggregateReply>>(
            "missing_index",
            &ProfileOptions::new(),
            ALL_PRODUCTS_QUERY,
            &AggregateOptions::new(),
        )
        .unwrap_err();
    let message = server_error_message(error);
    // Older Redis versions word the error without the error code.
    assert!(
        [
            "missing_index: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_profile_of_a_missing_index() {
    // The valkey-search version under test has no FT.PROFILE, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_profile_of_a_missing_index(&mut ctx.connection());
}

fn run_ft_hybrid<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let search = HybridSearch::new("shoes|boots");
    let nearest = HybridVectorSearch::new(format!("@{VECTOR_FIELD_NAME}"), "$blob").knn(3);
    let options = HybridOptions::new()
        .combine(HybridCombine::rrf().yield_score_as("score"))
        .load(&["@__key", "@title"])
        .param("blob", vector([1.0, 0.0]));
    let reply: HybridReply = con
        .ft_hybrid(PRODUCTS_INDEX, &search, &nearest, &options)
        .unwrap();

    assert_eq!(reply.total_results, 3);
    // product:1 is first in both searches. product:2 matches the text only as the second
    // term, and its vector is the farthest. product:3 does not match the text.
    let rows: Vec<_> = reply
        .results
        .iter()
        .map(|row| (field(row, "__key"), field(row, "title")))
        .collect();
    assert_eq!(
        rows,
        [
            ("product:1", "running shoes"),
            ("product:2", "leather boots"),
            ("product:3", "wool hat"),
        ]
        .map(|(key, title)| (key.to_owned(), title.to_owned()))
    );
    let scores: Vec<f64> = reply
        .results
        .iter()
        .map(|row| redis::from_redis_value_ref(&row["score"]).unwrap())
        .collect();
    assert!(scores.is_sorted_by(|a, b| a >= b), "{scores:?}");
}

#[test]
fn test_module_search_ft_hybrid() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_4, &[Module::Search]);
    run_ft_hybrid(&mut ctx.connection(), |_| {});
}

fn run_ft_hybrid_with_a_syntax_error<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let error = con
        .ft_hybrid::<_, HybridReply>(
            PRODUCTS_INDEX,
            &HybridSearch::new("@title:(shoes"),
            &HybridVectorSearch::new(format!("@{VECTOR_FIELD_NAME}"), "$blob"),
            &HybridOptions::new().param("blob", vector([1.0, 0.0])),
        )
        .unwrap_err();
    assert_eq!(
        server_error_message(error),
        "SEARCH_SYNTAX Syntax error at offset 8 near shoes"
    );
}

#[test]
fn test_module_search_ft_hybrid_with_a_syntax_error() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_4, &[Module::Search]);
    run_ft_hybrid_with_a_syntax_error(&mut ctx.connection(), |_| {});
}

#[test]
fn test_module_search_ft_hybrid_on_a_server_without_the_command() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    if ctx.supports(REDIS_SEARCH_8_4) {
        return;
    }

    let error = ctx
        .connection()
        .ft_hybrid::<_, HybridReply>(
            PRODUCTS_INDEX,
            &HybridSearch::new("shoes"),
            &HybridVectorSearch::new("@embedding", "$blob"),
            &HybridOptions::new(),
        )
        .unwrap_err();
    assert_eq!(
        server_error_message(error),
        "ERR unknown command 'FT.HYBRID', with args beginning with: \
         'products' 'SEARCH' 'shoes' 'VSIM' '@embedding' '$blob' "
    );
}

fn suggestions_of<'a>(reply: &'a SpellCheckReply, term: &str) -> Vec<&'a str> {
    let term = reply.terms.iter().find(|entry| entry.term == term).unwrap();
    term.suggestions
        .iter()
        .map(|suggestion| suggestion.suggestion.as_str())
        .collect()
}

fn run_ft_spellcheck<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);
    assert_eq!(con.ft_dictadd("spellcheck_brands", "shoez"), Ok(1));

    let reply: SpellCheckReply = con
        .ft_spellcheck(PRODUCTS_INDEX, "shoos bots", &SpellCheckOptions::new())
        .unwrap();
    assert_eq!(reply.terms.len(), 2);
    assert_eq!(suggestions_of(&reply, "shoos"), ["shoes"]);
    assert_eq!(suggestions_of(&reply, "bots"), ["boots"]);
    for term in &reply.terms {
        assert!(term.suggestions[0].score > 0.0, "{term:?}");
    }

    let options = SpellCheckOptions::new()
        .distance(2)
        .include_terms("spellcheck_brands");
    let reply: SpellCheckReply = con
        .ft_spellcheck(PRODUCTS_INDEX, "shoos zzzzzz", &options)
        .unwrap();
    assert_eq!(suggestions_of(&reply, "shoos"), ["shoes", "shoez"]);
    assert!(suggestions_of(&reply, "zzzzzz").is_empty());
}

#[test]
fn test_module_search_ft_spellcheck() {
    // The valkey-search version under test has no FT.SPELLCHECK, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_spellcheck(&mut ctx.connection(), |_| {});
}

fn run_ft_spellcheck_with_a_missing_dictionary<C, F>(con: &mut C, sync: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_products_index(con, sync);

    let options = SpellCheckOptions::new().include_terms("missing_dictionary");
    let error = con
        .ft_spellcheck::<_, _, SpellCheckReply>(PRODUCTS_INDEX, "shoos", &options)
        .unwrap_err();
    assert_eq!(
        server_error_message(error),
        "Dict does not exist: missing_dictionary"
    );
}

#[test]
fn test_module_search_ft_spellcheck_with_a_missing_dictionary() {
    // The valkey-search version under test has no FT.SPELLCHECK, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_spellcheck_with_a_missing_dictionary(&mut ctx.connection(), |_| {});
}

fn run_ft_suggestion_commands<C: redis::ConnectionLike>(con: &mut C) {
    let key = "suggestion_commands_names";
    assert_eq!(con.ft_suglen(key), Ok(0));
    assert_eq!(
        con.ft_sugget(key, "run", &SugGetOptions::new()),
        Ok(Vec::<String>::new())
    );

    assert_eq!(
        con.ft_sugadd(key, "running socks", 1.0, &SugAddOptions::new()),
        Ok(1)
    );
    assert_eq!(
        con.ft_sugadd(
            key,
            "running shoes",
            1.0,
            &SugAddOptions::new().payload("product:1")
        ),
        Ok(2)
    );
    assert_eq!(
        con.ft_sugadd(key, "rain boots", 1.0, &SugAddOptions::new()),
        Ok(3)
    );
    // The suggestion exists, so the size stays the same and the score grows.
    assert_eq!(
        con.ft_sugadd(key, "running shoes", 2.0, &SugAddOptions::new().increment()),
        Ok(3)
    );
    assert_eq!(con.ft_suglen(key), Ok(3));

    let names: Vec<String> = con.ft_sugget(key, "run", &SugGetOptions::new()).unwrap();
    assert_eq!(names, ["running shoes", "running socks"]);

    let scored: Vec<(String, f64)> = con
        .ft_sugget(key, "run", &SugGetOptions::new().with_scores())
        .unwrap();
    let names: Vec<&str> = scored.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["running shoes", "running socks"]);
    assert!(scored[0].1 > scored[1].1, "{scored:?}");

    let with_payloads: Vec<(String, Option<String>)> = con
        .ft_sugget(key, "run", &SugGetOptions::new().with_payloads())
        .unwrap();
    assert_eq!(
        with_payloads,
        [
            ("running shoes".to_owned(), Some("product:1".to_owned())),
            ("running socks".to_owned(), None),
        ]
    );

    let options = SugGetOptions::new().with_scores().with_payloads().max(1);
    let best: Vec<(String, f64, Option<String>)> = con.ft_sugget(key, "run", &options).unwrap();
    assert_eq!(best.len(), 1);
    assert_eq!(best[0].0, "running shoes");
    assert_eq!(best[0].2.as_deref(), Some("product:1"));

    let fuzzy: Vec<String> = con
        .ft_sugget(key, "rvn", &SugGetOptions::new().fuzzy())
        .unwrap();
    assert_eq!(fuzzy, ["running shoes", "running socks"]);

    assert_eq!(con.ft_sugdel(key, "running socks"), Ok(true));
    assert_eq!(con.ft_sugdel(key, "running socks"), Ok(false));
    assert_eq!(con.ft_suglen(key), Ok(2));
    let names: Vec<String> = con.ft_sugget(key, "run", &SugGetOptions::new()).unwrap();
    assert_eq!(names, ["running shoes"]);
}

#[test]
fn test_module_search_ft_suggestion_commands() {
    // The valkey-search version under test has no suggestion commands, so this runs on
    // Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_suggestion_commands(&mut ctx.connection());
}

fn run_ft_suggestion_commands_on_a_key_of_another_type<C: redis::ConnectionLike>(con: &mut C) {
    let key = "suggestion_commands_string";
    assert_eq!(con.set(key, "value"), Ok(()));

    let wrong_type = "WRONGTYPE Operation against a key holding the wrong kind of value";
    let error = con
        .ft_sugadd::<_, _, usize>(key, "running shoes", 1.0, &SugAddOptions::new())
        .unwrap_err();
    assert_eq!(server_error_message(error), wrong_type);
    let error = con
        .ft_sugget::<_, _, Vec<String>>(key, "run", &SugGetOptions::new())
        .unwrap_err();
    assert_eq!(server_error_message(error), wrong_type);
    let error = con.ft_suglen::<_, usize>(key).unwrap_err();
    assert_eq!(server_error_message(error), wrong_type);
}

#[test]
fn test_module_search_ft_suggestion_commands_on_a_key_of_another_type() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_suggestion_commands_on_a_key_of_another_type(&mut ctx.connection());
}

// FT.DROPINDEX and FT._LIST

/// Creates an index over the keys that start with `prefix`, and adds one document to it.
/// Returns the key of the document.
fn create_index_with_a_document<C, F>(
    con: &mut C,
    index_name: &str,
    prefix: &str,
    on_created: &mut F,
) -> String
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let options = CreateOptions::new().on(IndexDataType::Hash).prefix(prefix);
    let schema = SearchSchema::new(TEXT_FIELD_NAME, SchemaTextField::new());
    assert_eq!(
        con.ft_create(index_name, &options, &schema),
        Ok("OK".to_string())
    );
    on_created(index_name);
    let key = format!("{prefix}1");
    assert_eq!(con.hset(&key, TEXT_FIELD_NAME, "one"), Ok(1));
    key
}

fn run_ft_list<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_index_with_a_document(con, "list_index_a", "list_a:", &mut on_created);
    create_index_with_a_document(con, "list_index_b", "list_b:", &mut on_created);

    let index_names: Vec<String> = con.ft_list().unwrap();
    // The readiness wait of a valkey-search cluster can leave a probe index of its own.
    let mut index_names: Vec<String> = index_names
        .into_iter()
        .filter(|name| name.starts_with("list_index_"))
        .collect();
    index_names.sort();
    assert_eq!(index_names, vec!["list_index_a", "list_index_b"]);
}

#[test]
fn test_module_search_ft_list() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_list(&mut ctx.connection(), |_| {});
}

fn run_ft_dropindex_keeps_the_documents<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let key = create_index_with_a_document(con, "kept_index", "kept:", &mut on_created);

    assert_eq!(
        con.ft_dropindex("kept_index", &DropIndexOptions::new()),
        Ok(())
    );
    assert_eq!(con.exists(&key), Ok(true));
}

#[test]
fn test_module_search_ft_dropindex_keeps_the_documents() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    let mut con = ctx.connection();
    run_ft_dropindex_keeps_the_documents(&mut con, |_| {});
    assert_eq!(con.ft_list(), Ok(Vec::<String>::new()));
}

fn run_ft_dropindex_deletes_the_documents<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

    let key = create_index_with_a_document(con, "deleted_index", "deleted:", &mut on_created);

    let options = DropIndexOptions::new().delete_documents();
    assert_eq!(con.ft_dropindex("deleted_index", &options), Ok(()));
    // The server deletes the documents after it replies.
    let deadline = std::time::Instant::now() + TIMEOUT;
    while con.exists(&key) == Ok(true) {
        assert!(
            std::time::Instant::now() < deadline,
            "{key} was not deleted within {TIMEOUT:?}"
        );
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn test_module_search_ft_dropindex_deletes_the_documents() {
    // valkey-search has no DD argument, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_dropindex_deletes_the_documents(&mut ctx.connection(), |_| {});
}

fn run_ft_dropindex_rejects_delete_documents<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_index_with_a_document(con, "rejected_index", "rejected:", &mut on_created);

    let options = DropIndexOptions::new().delete_documents();
    let error = con
        .ft_dropindex::<_, ()>("rejected_index", &options)
        .unwrap_err();
    assert_eq!(
        server_error_message(error),
        "ERR wrong number of arguments for 'FT.DROPINDEX' command"
    );
}

#[test]
fn test_module_search_ft_dropindex_rejects_delete_documents() {
    let ctx = run_test_if_version_supported!(VALKEY_SEARCH_ANY, &[Module::Search]);
    run_ft_dropindex_rejects_delete_documents(&mut ctx.connection(), |_| {});
}

fn run_ft_dropindex_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_dropindex::<_, ()>("missing_index", &DropIndexOptions::new())
        .unwrap_err();
    let message = server_error_message(error);
    // Each server, and older Redis versions, word the error differently.
    assert!(
        [
            "missing_index: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
            "Index with name 'missing_index' not found in database 0",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_dropindex_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(
        &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..],
        &[Module::Search]
    );
    run_ft_dropindex_of_a_missing_index(&mut ctx.connection());
}

// FT.ALIASADD, FT.ALIASUPDATE and FT.ALIASDEL

/// Returns the name of the index that `name` resolves to, where `name` is an index or an alias.
fn resolve_index_name<C: redis::ConnectionLike>(
    con: &mut C,
    name: &str,
) -> redis::RedisResult<String> {
    let mut info: std::collections::HashMap<String, redis::Value> =
        redis::cmd("FT.INFO").arg(name).query(con)?;
    redis::from_redis_value(info.remove("index_name").unwrap()).map_err(Into::into)
}

/// Polls until `name` resolves to `expected`, where `None` means that it does not resolve. In a
/// cluster, a change to an alias reaches the other nodes after the command replies.
fn wait_until_resolved<C: redis::ConnectionLike>(con: &mut C, name: &str, expected: Option<&str>) {
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let resolved = resolve_index_name(con, name);
        if resolved.as_deref().ok() == expected {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{name} still resolved to {resolved:?} after {TIMEOUT:?}"
        );
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn run_ft_alias_commands<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    create_index_with_a_document(con, "alias_index_a", "alias_a:", &mut on_created);
    create_index_with_a_document(con, "alias_index_b", "alias_b:", &mut on_created);

    assert_eq!(con.ft_aliasadd("alias", "alias_index_a"), Ok(()));
    wait_until_resolved(con, "alias", Some("alias_index_a"));

    assert_eq!(con.ft_aliasupdate("alias", "alias_index_b"), Ok(()));
    wait_until_resolved(con, "alias", Some("alias_index_b"));

    assert_eq!(con.ft_aliasdel("alias"), Ok(()));
    wait_until_resolved(con, "alias", None);
    let message = server_error_message(resolve_index_name(con, "alias").unwrap_err());
    // Older Redis versions word the error differently.
    assert!(
        [
            "alias: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: alias",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );

    let error = con.ft_aliasdel::<_, ()>("alias").unwrap_err();
    assert_eq!(server_error_message(error), "Alias does not exist");
}

#[test]
fn test_module_search_ft_alias_commands() {
    // valkey-search has no alias commands, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_alias_commands(&mut ctx.connection(), |_| {});
}

// FT.ALTER

/// Returns the names of the attributes of an index, sorted.
fn attribute_names<C: redis::ConnectionLike>(con: &mut C, index_name: &str) -> Vec<String> {
    type Entries = std::collections::HashMap<String, redis::Value>;
    let mut info: Entries = redis::cmd("FT.INFO").arg(index_name).query(con).unwrap();
    let attributes: Vec<Entries> =
        redis::from_redis_value(info.remove("attributes").unwrap()).unwrap();
    let mut names: Vec<String> = attributes
        .into_iter()
        .map(|mut attribute| {
            redis::from_redis_value(attribute.remove("attribute").unwrap()).unwrap()
        })
        .collect();
    names.sort();
    names
}

fn run_ft_alter<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
    const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

    create_index_with_a_document(con, "altered_index", "altered:", &mut on_created);
    assert_eq!(attribute_names(con, "altered_index"), vec![TEXT_FIELD_NAME]);

    let schema = schema! {
        NUMERIC_FIELD_NAME => SchemaNumericField::new(),
        TAG_FIELD_NAME => SchemaTagField::new(),
    };
    assert_eq!(
        con.ft_alter("altered_index", &AlterOptions::new(), &schema),
        Ok(())
    );
    // In a cluster, the new attributes reach the other nodes after the command replies.
    let expected = vec![TAG_FIELD_NAME, NUMERIC_FIELD_NAME, TEXT_FIELD_NAME];
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let names = attribute_names(con, "altered_index");
        if names == expected {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "attributes were still {names:?} after {TIMEOUT:?}"
        );
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn test_module_search_ft_alter() {
    // valkey-search has no FT.ALTER, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_alter(&mut ctx.connection(), |_| {});
}

fn run_ft_alter_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let schema = SearchSchema::new(TEXT_FIELD_NAME, SchemaTextField::new());
    let error = con
        .ft_alter::<_, ()>("missing_index", &AlterOptions::new(), &schema)
        .unwrap_err();
    let message = server_error_message(error);
    // Older Redis versions word the error differently.
    assert!(
        [
            "missing_index: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

#[test]
fn test_module_search_ft_alter_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_alter_of_a_missing_index(&mut ctx.connection());
}

/// Polls until the dictionary holds exactly the given terms, because a cluster applies a
/// dictionary change on the other nodes after the command returns.
fn wait_until_dict_holds<C: redis::ConnectionLike>(con: &mut C, dict: &str, expected: &[&str]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let mut terms: Vec<String> = con.ft_dictdump(dict).unwrap();
        terms.sort_unstable();
        if terms == expected {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{dict} holds {terms:?}, expected {expected:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn run_ft_dict_commands<C: redis::ConnectionLike>(con: &mut C) {
    let dict = "dict_commands_brands";
    assert_eq!(con.ft_dictdump(dict), Ok(Vec::<String>::new()));

    assert_eq!(con.ft_dictadd(dict, &["acme", "globex", "initech"]), Ok(3));
    wait_until_dict_holds(con, dict, &["acme", "globex", "initech"]);

    // Only the new term counts.
    assert_eq!(con.ft_dictadd(dict, &["acme", "umbrella"]), Ok(1));
    wait_until_dict_holds(con, dict, &["acme", "globex", "initech", "umbrella"]);

    // Only the term that the dictionary holds counts.
    assert_eq!(con.ft_dictdel(dict, &["globex", "missing_term"]), Ok(1));
    wait_until_dict_holds(con, dict, &["acme", "initech", "umbrella"]);

    assert_eq!(con.ft_dictdel(dict, "acme"), Ok(1));
    wait_until_dict_holds(con, dict, &["initech", "umbrella"]);
}

#[test]
fn test_module_search_ft_dict_commands() {
    // valkey-search has no dictionaries, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_dict_commands(&mut ctx.connection());
}

/// Polls until `read` returns `expected`, because a cluster applies a change on the other
/// nodes after the command returns.
fn wait_until_equal<T, R>(expected: &T, mut read: R)
where
    T: PartialEq + std::fmt::Debug,
    R: FnMut() -> T,
{
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let value = read();
        if &value == expected {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "got {value:?}, expected {expected:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn assert_missing_index_error(error: redis::RedisError) {
    let message = server_error_message(error);
    // Older Redis versions word the error differently.
    assert!(
        [
            "missing_index: no such index",
            "SEARCH_INDEX_NOT_FOUND Index not found: missing_index",
        ]
        .contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

type SynonymGroups = std::collections::HashMap<String, Vec<String>>;

fn run_ft_synonym_commands<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let index = "synonym_index";
    create_index_with_a_document(con, index, "synonym:", &mut on_created);
    assert_eq!(con.ft_syndump(index), Ok(SynonymGroups::new()));

    assert_eq!(
        con.ft_synupdate(
            index,
            "footwear",
            &SynUpdateOptions::new(),
            &["shoes", "sneakers"]
        ),
        Ok(())
    );
    assert_eq!(
        con.ft_synupdate(
            index,
            "sport",
            &SynUpdateOptions::new().skip_initial_scan(),
            &["sneakers", "ball"]
        ),
        Ok(())
    );

    let expected: SynonymGroups = [
        ("shoes", vec!["footwear"]),
        ("sneakers", vec!["footwear", "sport"]),
        ("ball", vec!["sport"]),
    ]
    .into_iter()
    .map(|(term, groups)| {
        let groups = groups.into_iter().map(str::to_owned).collect();
        (term.to_owned(), groups)
    })
    .collect();
    wait_until_equal(&expected, || {
        let mut groups_of_term: SynonymGroups = con.ft_syndump(index).unwrap();
        for groups in groups_of_term.values_mut() {
            groups.sort_unstable();
        }
        groups_of_term
    });
}

#[test]
fn test_module_search_ft_synonym_commands() {
    // valkey-search has no synonym groups, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_synonym_commands(&mut ctx.connection(), |_| {});
}

fn run_ft_synonym_commands_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_synupdate::<_, _, _, ()>(
            "missing_index",
            "footwear",
            &SynUpdateOptions::new(),
            "shoes",
        )
        .unwrap_err();
    assert_missing_index_error(error);

    let error = con
        .ft_syndump::<_, SynonymGroups>("missing_index")
        .unwrap_err();
    assert_missing_index_error(error);
}

#[test]
fn test_module_search_ft_synonym_commands_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_synonym_commands_of_a_missing_index(&mut ctx.connection());
}

fn run_ft_tagvals<C, F>(con: &mut C, mut on_created: F)
where
    C: redis::ConnectionLike,
    F: FnMut(&str),
{
    let index = "tagvals_index";
    let options = CreateOptions::new()
        .on(IndexDataType::Hash)
        .prefix("tagvals:");
    let schema = schema! {
        TEXT_FIELD_NAME => SchemaTextField::new(),
        TAG_FIELD_NAME => SchemaTagField::new(),
    };
    assert_eq!(
        con.ft_create(index, &options, &schema),
        Ok("OK".to_string())
    );
    on_created(index);
    for (id, condition) in [(1, "new"), (2, "used"), (3, "new"), (4, "refurbished")] {
        let key = format!("tagvals:{id}");
        assert_eq!(con.hset(key, TAG_FIELD_NAME, condition), Ok(1));
    }

    let expected = ["new", "refurbished", "used"].map(str::to_owned).to_vec();
    wait_until_equal(&expected, || {
        let mut values: Vec<String> = con.ft_tagvals(index, TAG_FIELD_NAME).unwrap();
        values.sort_unstable();
        values
    });
}

#[test]
fn test_module_search_ft_tagvals() {
    // valkey-search has no FT.TAGVALS, so this runs on Redis only.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_tagvals(&mut ctx.connection(), |_| {});
}

#[test]
fn test_module_search_ft_tagvals_of_a_text_field() {
    // This runs on standalone only: a Redis 8.0 cluster replies with a damaged error text.
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    let mut con = ctx.connection();
    create_index_with_a_document(&mut con, "tagvals_text_index", "tagvals_text:", &mut |_| {});

    let error = con
        .ft_tagvals::<_, _, Vec<String>>("tagvals_text_index", TEXT_FIELD_NAME)
        .unwrap_err();
    let message = server_error_message(error);
    // Older Redis versions word the error without the error code.
    assert!(
        ["Not a tag field", "SEARCH_ATTR_BAD Not a tag field"].contains(&message.as_str()),
        "unexpected error: {message}"
    );
}

fn run_ft_tagvals_of_a_missing_index<C: redis::ConnectionLike>(con: &mut C) {
    let error = con
        .ft_tagvals::<_, _, Vec<String>>("missing_index", TAG_FIELD_NAME)
        .unwrap_err();
    assert_missing_index_error(error);
}

#[test]
fn test_module_search_ft_tagvals_of_a_missing_index() {
    let ctx = run_test_if_version_supported!(REDIS_SEARCH_8_0, &[Module::Search]);
    run_ft_tagvals_of_a_missing_index(&mut ctx.connection());
}

#[cfg(feature = "cluster")]
mod cluster {
    use super::*;

    #[test]
    fn test_module_search_simple_ft_create() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_simple_ft_create(&mut ctx.connection(), "index", |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_text_field() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_text_field(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_tag_field() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_tag_field(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_numeric_field() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_numeric_field(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_geo_field() {
        // Redis-only: valkey-search has no GEO field type.
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_geo_field(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_geoshape_field() {
        // Redis-only: valkey-search has no GEOSHAPE field type.
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_geoshape_field(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_flat_vector_field() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_flat_vector_field(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_hnsw_vector_field() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_hnsw_vector_field(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_create_schema_vamana_vector_field() {
        // Redis-only: valkey-search has no SVS-VAMANA algorithm. The algorithm was introduced in Redis 8.2.
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_2);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_create_schema_vamana_vector_field(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_info() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_info(&mut ctx.connection(), is_valkey, |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_info_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_info_of_a_missing_index(&mut ctx.connection());
    }

    /// Waits until every primary has the index and has indexed its documents.
    fn sync_primaries(primaries: &mut PrimaryConnections) -> impl FnMut(&str) + '_ {
        |name| {
            primaries.assert_index_propagated(name);
            primaries.for_each(|con| wait_until_indexed(con, name));
        }
    }

    #[test]
    fn test_module_search_ft_search_without_options() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_search_without_options(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_search_with_return_sort_and_limit() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_search_with_return_sort_and_limit(
            &mut ctx.connection(),
            is_valkey,
            sync_primaries(&mut primaries),
        );
    }

    #[test]
    fn test_module_search_ft_search_knn_with_a_vector_parameter() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let is_valkey = ctx.supports(VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_search_knn_with_a_vector_parameter(
            &mut ctx.connection(),
            is_valkey,
            sync_primaries(&mut primaries),
        );
    }

    #[test]
    fn test_module_search_ft_search_with_a_syntax_error() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_search_with_a_syntax_error(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_search_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_search_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_search_with_scores() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_search_with_scores(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_aggregate_group_and_sum() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_aggregate_group_and_sum(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_aggregate_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_aggregate_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_cursor_read_to_the_end() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_cursor_read_to_the_end(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_cursor_del() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_cursor_del(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_explain() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_explain(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_explain_with_a_syntax_error() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_explain_with_a_syntax_error(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_profile_search() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_profile_search(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_profile_aggregate() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_profile_aggregate(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_profile_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        run_ft_profile_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_hybrid() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_4);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_hybrid(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_hybrid_with_a_syntax_error() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_4);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_hybrid_with_a_syntax_error(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_spellcheck() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_spellcheck(&mut ctx.connection(), sync_primaries(&mut primaries));
    }

    #[test]
    fn test_module_search_ft_spellcheck_with_a_missing_dictionary() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_spellcheck_with_a_missing_dictionary(
            &mut ctx.connection(),
            sync_primaries(&mut primaries),
        );
    }

    #[test]
    fn test_module_search_ft_suggestion_commands() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        run_ft_suggestion_commands(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_suggestion_commands_on_a_key_of_another_type() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        run_ft_suggestion_commands_on_a_key_of_another_type(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_create_in_sync_cluster_pipeline() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);

        redis::cluster::cluster_pipe()
            .cmd("FT.CREATE")
            .arg("pipeline_index")
            .arg("ON")
            .arg("HASH")
            .arg("SCHEMA")
            .arg("title")
            .arg("TEXT")
            .exec(&mut ctx.connection())
            .unwrap();

        primaries.assert_index_propagated("pipeline_index");
    }

    // Half the nodes are replicas, so the chance of a false negative is (1/2)^10, about 0.1%.
    const SINGLE_WRITES: usize = 10;

    fn ft_create(index_name: &str) -> redis::Cmd {
        let mut cmd = redis::cmd("FT.CREATE");
        cmd.arg(index_name)
            .arg("ON")
            .arg("HASH")
            .arg("SCHEMA")
            .arg("title")
            .arg("TEXT");
        cmd
    }

    #[test]
    fn test_module_search_writes_skip_replicas_in_sync_cluster() {
        let ctx = setup_cluster_with_replicas_and_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        wait_for_search_ready(&ctx);
        let mut con = ctx.connection();

        for i in 0..SINGLE_WRITES {
            ft_create(&format!("index_{i}")).exec(&mut con).unwrap();
        }

        redis::cluster::cluster_pipe()
            .add_command(ft_create("pipeline_index"))
            .get("key")
            .exec(&mut con)
            .unwrap();
    }

    #[cfg(feature = "cluster-async")]
    #[test_macros::async_test]
    async fn test_module_search_writes_skip_replicas_in_async_cluster() {
        let ctx = setup_cluster_with_replicas_and_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        wait_for_search_ready(&ctx);
        let mut con = ctx.async_connection().await;

        for i in 0..SINGLE_WRITES {
            ft_create(&format!("index_{i}"))
                .exec_async(&mut con)
                .await
                .unwrap();
        }

        // This `GET` reads from a replica, but `FT.CREATE` in the same pipeline must still reach a
        // primary.
        redis::pipe()
            .add_command(ft_create("pipeline_index"))
            .get("key")
            .exec_async(&mut con)
            .await
            .unwrap();
    }

    #[test]
    fn test_module_search_ft_list() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        // Every primary has every index. The list must still name each index once.
        run_ft_list(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_dropindex_keeps_the_documents() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_dropindex_keeps_the_documents(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_dropindex_deletes_the_documents() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_dropindex_deletes_the_documents(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_dropindex_rejects_delete_documents() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, VALKEY_SEARCH_ANY);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_dropindex_rejects_delete_documents(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_dropindex_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, &[REDIS_SEARCH_8_0, VALKEY_SEARCH_ANY][..]);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_dropindex_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_alias_commands() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_alias_commands(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_alter() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_alter(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_alter_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_alter_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_dict_commands() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        // Wait until Search is ready on every primary, so each command reaches a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_dict_commands(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_synonym_commands() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_synonym_commands(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_synonym_commands_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_synonym_commands_of_a_missing_index(&mut ctx.connection());
    }

    #[test]
    fn test_module_search_ft_tagvals() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        let mut primaries = PrimaryConnections::from_cluster(&ctx);
        run_ft_tagvals(&mut ctx.connection(), |name| {
            primaries.assert_index_propagated(name);
        });
    }

    #[test]
    fn test_module_search_ft_tagvals_of_a_missing_index() {
        let ctx = setup_cluster_with_search_module();
        skip_if_context_does_not_support!(ctx, REDIS_SEARCH_8_0);
        // Wait until Search is ready on every primary, so the error comes from a ready node.
        PrimaryConnections::from_cluster(&ctx);
        run_ft_tagvals_of_a_missing_index(&mut ctx.connection());
    }
}
