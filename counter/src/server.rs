//! `POST /` takes a message, `GET /` gives the sums to everybody.

use crate::message::{LONGEST, rows};
use worker::{Context, Env, Method, Request, Response, Result, event, query};

/// What is rarer than this is not shown to everybody.
const FEWEST: u32 = 20;

#[event(fetch)]
async fn fetch(mut request: Request, env: Env, _: Context) -> Result<Response> {
    match (request.method(), request.path().as_str()) {
        (Method::Post, "/") => add(&mut request, &env).await,
        (Method::Get, "/") => show(&env).await,
        _ => Response::error("Not here", 404),
    }
}

async fn add(request: &mut Request, env: &Env) -> Result<Response> {
    let from = request.headers().get("CF-Connecting-IP")?.unwrap_or_default();
    if !env.rate_limiter("SLOWLY")?.limit(from).await?.success {
        return Response::error("Too many", 429);
    }
    let long = request.headers().get("Content-Length")?.and_then(|l| l.parse::<usize>().ok());
    if long.is_none_or(|l| l > LONGEST) {
        return Response::error("Too long", 413);
    }
    let Some(rows) = rows(&request.text().await?) else { return Response::error("Not understood", 400) };
    let sums = env.d1("SUMS")?;
    let all = rows.iter().map(|r| {
        query!(
            &sums,
            "INSERT INTO sums VALUES (date('now'), ?1, ?2, 1, ?3)
             ON CONFLICT DO UPDATE SET messages = messages + 1, times = times + excluded.times",
            r.kind, r.name, r.times
        )
    });
    // All of them or none.
    sums.batch(all.collect::<Result<Vec<_>>>()?).await?;
    Ok(Response::empty()?.with_status(204))
}

async fn show(env: &Env) -> Result<Response> {
    let sums = env.d1("SUMS")?;
    let all = query!(
        &sums,
        "SELECT kind, name, SUM(messages) AS messages, SUM(times) AS times FROM sums
         WHERE day > date('now', '-90 days') GROUP BY kind, name HAVING SUM(messages) >= ?1
         ORDER BY kind, messages DESC",
        FEWEST
    )?;
    let rows: Vec<serde_json::Value> = all.all().await?.results()?;
    let mut answer = Response::from_json(&rows)?;
    answer.headers_mut().set("Access-Control-Allow-Origin", "*")?;
    answer.headers_mut().set("Cache-Control", "public, max-age=3600")?;
    Ok(answer)
}
