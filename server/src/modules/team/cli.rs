//! Command line: create an owner, reset a password. Both read the password from
//! `DEACONS_PASSWORD` (never from an argument, so it stays out of shell history),
//! or generate one with `--generate`.

use anyhow::{bail, Context, Result};
use sqlx::PgPool;

use crate::util;

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn password(args: &[String]) -> Result<(String, bool)> {
    if args.iter().any(|a| a == "--generate") {
        return Ok((util::random_password(14), true));
    }
    match std::env::var("DEACONS_PASSWORD") {
        Ok(p) if !p.is_empty() => {
            util::check_password_rule(&p).map_err(anyhow::Error::msg)?;
            Ok((p, false))
        }
        _ => bail!("set DEACONS_PASSWORD (8+ characters), or pass --generate"),
    }
}

/// `deacons-server owner --email a@b.c --name "Ada Lovelace" [--generate] [--promote]`
pub async fn owner(db: &PgPool, args: &[String]) -> Result<()> {
    let email = flag(args, "--email").context("--email is required")?.trim().to_lowercase();
    if !util::valid_email(&email) {
        bail!("that isn't a valid email address");
    }
    let name = flag(args, "--name").unwrap_or_default();
    let (fname, lname) = name.trim().split_once(' ').map(|(a, b)| (a.to_string(), b.trim().to_string())).unwrap_or((name.trim().to_string(), String::new()));
    let owner_role: uuid::Uuid = sqlx::query_scalar("SELECT id FROM rbac.role WHERE name = 'owner'").fetch_one(db).await.context("run `deacons-server migrate` first")?;
    let existing: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM auth.users WHERE lower(email) = $1 AND deleted_at IS NULL").bind(&email).fetch_optional(db).await?;
    let (pw, generated) = match existing {
        Some(_) if args.iter().any(|a| a == "--promote") && std::env::var("DEACONS_PASSWORD").is_err() && !args.iter().any(|a| a == "--generate") => (String::new(), false),
        _ => password(args)?,
    };
    let id = match existing {
        Some(id) => {
            if !args.iter().any(|a| a == "--promote") {
                bail!("{email} already has a login; add --promote to make them an owner");
            }
            sqlx::query("UPDATE auth.users SET role = 'admin' WHERE id = $1").bind(id).execute(db).await?;
            if !pw.is_empty() {
                sqlx::query("UPDATE auth.users SET password = $2 WHERE id = $1").bind(id).bind(util::hash_password(&pw)?).execute(db).await?;
            }
            id
        }
        None => sqlx::query_scalar("INSERT INTO auth.users (email, password, role, user_raw_meta_data) VALUES ($1, $2, 'admin', jsonb_build_object('fname', $3::text, 'lname', $4::text)) RETURNING id")
            .bind(&email)
            .bind(util::hash_password(&pw)?)
            .bind(&fname)
            .bind(&lname)
            .fetch_one(db)
            .await?,
    };
    sqlx::query("INSERT INTO rbac.member (user_id, role_id, assigned_by) VALUES ($1, $2, 'cli') ON CONFLICT (user_id) DO UPDATE SET role_id = EXCLUDED.role_id, assigned_by = 'cli', assigned_at = now()")
        .bind(id)
        .bind(owner_role)
        .execute(db)
        .await?;
    println!("Owner ready: {email}");
    if generated {
        println!("Password: {pw}");
    }
    Ok(())
}

/// `deacons-server reset-password --email a@b.c [--generate]`
pub async fn reset_password(db: &PgPool, args: &[String]) -> Result<()> {
    let email = flag(args, "--email").context("--email is required")?.trim().to_lowercase();
    let (pw, generated) = password(args)?;
    let n = sqlx::query("UPDATE auth.users SET password = $2 WHERE lower(email) = $1 AND deleted_at IS NULL").bind(&email).bind(util::hash_password(&pw)?).execute(db).await?.rows_affected();
    if n == 0 {
        bail!("{email}: no such user");
    }
    sqlx::query("UPDATE server.session SET revoked_at = now() WHERE kind = 'office' AND revoked_at IS NULL AND principal_id IN (SELECT id FROM auth.users WHERE lower(email) = $1)").bind(&email).execute(db).await?;
    println!("Password updated for {email}.");
    if generated {
        println!("Password: {pw}");
    }
    Ok(())
}
