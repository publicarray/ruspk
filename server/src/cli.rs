//! `ruspk create-admin` and `ruspk create-user`: accounts for a new installation.

use crate::api::account::{check_email, check_password, check_username};
use crate::models::Account;
use crate::{Connection, password};
use anyhow::{Context, Result, anyhow, bail};
use std::io::{IsTerminal, Write};

pub const USAGE: &str =
    "Usage: ruspk [migrate | ingest-logs [DIRECTORY] | create-admin [OPTIONS] | create-user [OPTIONS]
              | disable-2fa -u NAME]

Options: -u, --username NAME   -e, --email ADDRESS   -p, --password PASSWORD
ruspk asks for what is missing. Passwords on the command line are visible to
other users of the system.";

#[derive(Default, Debug, PartialEq)]
struct Options {
    username: Option<String>,
    email: Option<String>,
    password: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options> {
    let mut options = Options::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
            _ => (arg, None),
        };
        let option = match name.as_str() {
            "-u" | "--username" => &mut options.username,
            "-e" | "--email" => &mut options.email,
            "-p" | "--password" => &mut options.password,
            _ => bail!("Unknown option: {name}\n{USAGE}"),
        };
        *option = Some(
            value
                .or_else(|| args.next())
                .with_context(|| format!("{name} needs a value"))?,
        );
    }
    Ok(options)
}

fn read_line() -> Result<String> {
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        bail!("No input. Use the options instead:\n{USAGE}");
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

fn ask(question: &str, default: Option<&str>) -> Result<String> {
    match default {
        Some(default) => print!("{question} [{default}]: "),
        None => print!("{question}: "),
    }
    std::io::stdout().flush()?;
    let answer = read_line()?.trim().to_string();
    Ok(if answer.is_empty() {
        default.unwrap_or_default().to_string()
    } else {
        answer
    })
}

fn ask_password() -> Result<String> {
    if !std::io::stdin().is_terminal() {
        return read_line();
    }
    let password = rpassword::prompt_password("Password: ")?;
    if rpassword::prompt_password("Repeat password: ")? != password {
        bail!("The passwords are not the same.");
    }
    Ok(password)
}

/// Create an active user whose address counts as confirmed.
pub fn create_user(conn: &mut Connection, args: impl Iterator<Item = String>, admin: bool) -> Result<()> {
    let options = parse(args)?;
    let username = match options.username {
        Some(username) => username,
        None => ask("Username", admin.then_some("admin"))?,
    };
    check_username(&username).map_err(|e| anyhow!("{e}"))?;
    let email = match options.email {
        Some(email) => email,
        None => ask("E-mail", admin.then_some("admin@synocommunity.com"))?,
    };
    check_email(&email).map_err(|e| anyhow!("{e}"))?;
    if Account::by_email(conn, &email)?.is_some() || Account::by_username(conn, &username)?.is_some() {
        println!("A user with this name or address already exists. No changes made.");
        return Ok(());
    }
    let password = match options.password {
        Some(password) => password,
        None => ask_password()?,
    };
    check_password(&password).map_err(|e| anyhow!("{e}"))?;
    let roles: &[&str] = if admin {
        &["admin", "package_admin", "developer"]
    } else {
        &[]
    };
    Account::create(conn, &username, &email, &password::hash(&password)?, roles)?;
    if admin {
        println!("Created administrator {username}.");
    } else {
        println!("Created user {username}. An administrator can give them roles in the web UI.");
    }
    Ok(())
}

/// Turn off two-factor login, for an administrator who lost their phone and recovery codes.
pub fn disable_two_factor(conn: &mut Connection, args: impl Iterator<Item = String>) -> Result<()> {
    let options = parse(args)?;
    let account = match (&options.username, &options.email) {
        (Some(username), _) => Account::by_username(conn, username)?,
        (None, Some(email)) => Account::by_email(conn, email)?,
        (None, None) => bail!("Whose? Use -u NAME or -e ADDRESS"),
    }
    .context("There is no such user")?;
    if Account::disable_two_factor(conn, &[account.id])? == 0 {
        println!("Two-factor login is not on for {}.", account.username);
    } else {
        println!("Turned off two-factor login for {}.", account.username);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Result<Options> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn command_line() {
        let expected = Options {
            username: Some("me".into()),
            email: None,
            password: Some("-a=b".into()),
        };
        assert_eq!(options(&["-u", "me", "--password=-a=b"]).unwrap(), expected);
        assert_eq!(options(&["--username=me", "-p", "-a=b"]).unwrap(), expected);
        assert!(options(&["-u"]).is_err());
        assert!(options(&["me"]).is_err());
    }
}
