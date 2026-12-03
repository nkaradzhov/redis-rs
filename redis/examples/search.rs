#![cfg(feature = "search")]

//! Demonstrates the Search commands: create an index, add documents, query them, aggregate
//! them and read an aggregation in pages.

use redis::search::{
    AggregateGroupBy, AggregateOptions, AggregateReducer, AggregateReply, AggregateSortBy,
    CreateOptions, CursorOptions, CursorReadOptions, CursorReply, DropIndexOptions, IndexDataType,
    SchemaNumericField, SchemaTagField, SchemaTextField, SearchOptions, SearchReply, SortOrder,
};
use redis::{Commands, Connection, RedisResult, schema};

/// The index to use in the example
const INDEX: &str = "example_search_products";
/// The prefix of the keys that the index covers
const PREFIX: &str = "example_search_product:";

/// Creates an index over the hashes whose keys start with `PREFIX`
fn create_index(con: &mut Connection) -> RedisResult<()> {
    println!("Creating the index {INDEX} ...");

    let options = CreateOptions::new().on(IndexDataType::Hash).prefix(PREFIX);
    let schema = schema! {
        "title" => SchemaTextField::new(),
        "category" => SchemaTagField::new(),
        "price" => SchemaNumericField::new(),
    };
    let _: String = con.ft_create(INDEX, &options, &schema)?;

    Ok(())
}

/// Adds the documents. The server indexes a hash when it is written.
fn add_documents(con: &mut Connection) -> RedisResult<()> {
    println!("Adding documents ...");

    let products = [
        ("1", "running shoes", "shoes", 80),
        ("2", "leather boots", "shoes", 120),
        ("3", "trail shoes", "shoes", 95),
        ("4", "wool hat", "hats", 25),
    ];
    for (id, title, category, price) in products {
        let _: () = con.hset_multiple(
            format!("{PREFIX}{id}"),
            &[
                ("title", title.to_string()),
                ("category", category.to_string()),
                ("price", price.to_string()),
            ],
        )?;
    }

    Ok(())
}

/// Prints the two cheapest products whose title holds "shoes"
fn search(con: &mut Connection) -> RedisResult<()> {
    println!("Searching for shoes ...");

    let options = SearchOptions::new()
        .return_fields(&["title", "price"])
        .sort_by("price", SortOrder::Ascending)
        .limit(0, 2);
    let reply: SearchReply = con.ft_search(INDEX, "@title:shoes", &options)?;

    println!("  {} documents match", reply.total_results);
    for document in &reply.results {
        let title: String = redis::from_redis_value_ref(&document.fields["title"])?;
        let price: f64 = redis::from_redis_value_ref(&document.fields["price"])?;
        println!("  {}: {title}, {price}", document.id);
    }

    Ok(())
}

/// Prints the number of products and the sum of the prices in each category
fn aggregate(con: &mut Connection) -> RedisResult<()> {
    println!("Aggregating by category ...");

    let options = AggregateOptions::new()
        .group_by(
            AggregateGroupBy::new("@category")
                .reduce(AggregateReducer::count().alias("products"))
                .reduce(AggregateReducer::sum("@price").alias("total")),
        )
        .sort_by(AggregateSortBy::new().property("@total", SortOrder::Descending));
    let reply: AggregateReply = con.ft_aggregate(INDEX, "*", &options)?;

    for row in &reply.rows {
        let category: String = redis::from_redis_value_ref(&row["category"])?;
        let products: u64 = redis::from_redis_value_ref(&row["products"])?;
        let total: f64 = redis::from_redis_value_ref(&row["total"])?;
        println!("  {category}: {products} products, {total} in total");
    }

    Ok(())
}

/// Reads all titles through a cursor, two rows in each page
fn read_with_a_cursor(con: &mut Connection) -> RedisResult<()> {
    println!("Reading the titles in pages ...");

    let options = AggregateOptions::new().load("@title");
    let cursor = CursorOptions::new().count(2);
    let mut page: CursorReply = con.ft_aggregate_with_cursor(INDEX, "*", &options, &cursor)?;
    loop {
        for row in &page.results.rows {
            let title: String = redis::from_redis_value_ref(&row["title"])?;
            println!("  {title}");
        }
        // The server deletes the cursor after the last page and reports the ID 0.
        if page.cursor_id == 0 {
            break;
        }
        page = con.ft_cursor_read(INDEX, page.cursor_id, &CursorReadOptions::new())?;
    }

    Ok(())
}

/// Deletes the index and its documents
fn cleanup(con: &mut Connection) -> RedisResult<()> {
    println!("Deleting the index {INDEX} and its documents ...");

    con.ft_dropindex(INDEX, &DropIndexOptions::new().delete_documents())
}

fn main() -> RedisResult<()> {
    let client = redis::Client::open("redis://127.0.0.1/")?;
    let mut con = client.get_connection()?;

    create_index(&mut con)?;
    add_documents(&mut con)?;
    search(&mut con)?;
    aggregate(&mut con)?;
    read_with_a_cursor(&mut con)?;
    cleanup(&mut con)?;

    Ok(())
}
