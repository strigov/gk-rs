#![forbid(unsafe_code)]

use std::env;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gk_part_1::{chapter11, chapter12};
use gk_part_2::combined;
use legal_core::Report;
use serde::{Serialize, de::DeserializeOwned};

const HELP: &str = "\
gk — части первая и вторая ГК РФ

Запуск
  gk --catalog [номер главы] [--json]
  gk --article <номер статьи> [--json]
  gk --template <номер статьи | идентификатор ветви>
  gk --case [--json] <дело.json | ->
  gk [--limitation] [--json] <дело.json | ->
  gk -h | --help

По умолчанию рассчитывается срок по главе 11.
  --catalog     Вывести оглавление, в JSON также показать правила
  --article     Показать условия, последствия и источник
  --template    Создать JSON с неизвестными значениями фактов
  --case        Выполнить набор проверок по обеим частям ГК РФ
  --limitation  Рассчитать исковую давность по главе 12
  -             Прочитать дело из стандартного ввода (JSON в UTF-8)
  --json        Вывести отчёт в JSON с пояснениями к расчёту

Примеры
  cargo run -- --article 123.20-4
  cargo run -- --template 421:1:1
  cargo run -- --case examples/part1/contract.json
  cargo run -- --catalog 47.1
  cargo run -- --case examples/part2/sale.json
  cargo run -- examples/month.json
  cargo run -- --json examples/month.json
  cargo run -- --limitation --json examples/limitation/recognition.json

Коды выхода
  0  Расчёт завершён или выведена справка
  1  Ошибка ввода или вывода
  2  Не все проверки завершены. Причины указаны в отчёте";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("Ошибка. {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_none() {
        return print_output(HELP, ExitCode::SUCCESS);
    }

    let mut json = false;
    let mut mode = None;
    let mut source = None;
    for arg in args {
        if arg == "--help" || arg == "-h" {
            return print_output(HELP, ExitCode::SUCCESS);
        } else if arg == "--json" {
            json = true;
        } else if let Some(flag) = [
            "--limitation",
            "--case",
            "--article",
            "--template",
            "--catalog",
        ]
        .into_iter()
        .find(|&flag| arg == flag)
        {
            if mode.replace(flag).is_some() {
                return Err("Выберите один режим работы. См. gk --help.".into());
            }
        } else if arg != "-" && arg.to_string_lossy().starts_with('-') {
            return Err(format!(
                "Неизвестный параметр «{}». См. gk --help.",
                arg.to_string_lossy()
            ));
        } else if source.replace(PathBuf::from(arg)).is_some() {
            return Err("Укажите только один аргумент выбранного режима.".into());
        }
    }

    let selector = source.as_deref().and_then(Path::to_str);
    if mode == Some("--catalog") {
        let articles = combined::articles()
            .filter(|a| selector.is_none_or(|chapter| chapter == a.chapter))
            .collect::<Vec<_>>();
        if articles.is_empty() {
            return Err("Нет такой главы в частях первой и второй.".into());
        }
        if json {
            return print_json(&articles, ExitCode::SUCCESS);
        }
        let mut listing = String::new();
        let mut chapter = "";
        let mut part = "";
        for a in articles {
            if a.rules.title != part {
                if !part.is_empty() {
                    listing.push_str("\n\n");
                }
                part = a.rules.title;
                listing.push_str(&format!("{part} · {}", a.rules.edition));
            }
            if a.chapter != chapter {
                chapter = a.chapter;
                listing.push_str(&format!("\n\nГлава {chapter}. {}", a.chapter_title));
            }
            listing.push_str(&format!("\n  Статья {}. {}", a.number, a.title));
        }
        return print_output(listing, ExitCode::SUCCESS);
    }
    if mode == Some("--template") {
        let case = combined::Case::template(selector.ok_or("Укажите номер статьи или ветвь.")?)?;
        return print_json(&case, ExitCode::SUCCESS);
    }
    if mode == Some("--article") {
        let number = selector.ok_or("Укажите номер статьи.")?;
        let article =
            combined::article(number).ok_or_else(|| format!("Неизвестная статья «{number}»."))?;
        if json {
            return print_json(article, ExitCode::SUCCESS);
        }
        return print_output(article, ExitCode::SUCCESS);
    }
    let path = source.ok_or("Укажите файл или знак «-». См. gk --help.")?;
    match mode {
        Some("--case") => {
            let report =
                read_request::<combined::Case>(&path, "частей первой и второй")?.evaluate()?;
            let code = if report.is_resolved() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
            if json {
                print_json(&report, code)
            } else {
                print_output(report, code)
            }
        }
        Some("--limitation") => print_report(
            read_request::<chapter12::Request>(&path, "главы 12")?.evaluate(),
            json,
        ),
        _ => print_report(
            read_request::<chapter11::Request>(&path, "главы 11")?.evaluate(),
            json,
        ),
    }
}

fn print_report<T: Display + Serialize>(report: Report<T>, json: bool) -> Result<ExitCode, String> {
    let code = if report.is_resolved() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    };
    if json {
        print_json(&report, code)
    } else {
        print_output(report, code)
    }
}

fn print_json(value: &impl Serialize, code: ExitCode) -> Result<ExitCode, String> {
    let output = serde_json::to_string_pretty(value)
        .map_err(|err| format!("Не удалось сформировать JSON. {err}"))?;
    print_output(output, code)
}

fn read_request<T: DeserializeOwned>(path: &Path, scope: &str) -> Result<T, String> {
    let text = if path == Path::new("-") {
        io::read_to_string(io::stdin().lock())
            .map_err(|err| format!("Не удалось прочитать стандартный ввод. {err}"))?
    } else {
        fs::read_to_string(path)
            .map_err(|err| format!("Не удалось прочитать «{}». {err}", path.display()))?
    };
    let json = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(json)
        .map_err(|err| format!("Некорректное дело в формате JSON для {scope} ГК РФ. {err}"))
}

fn print_output(value: impl Display, code: ExitCode) -> Result<ExitCode, String> {
    writeln!(io::stdout().lock(), "{value}")
        .map_err(|err| format!("Не удалось вывести результат. {err}"))?;
    Ok(code)
}
