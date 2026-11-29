use std::env::set_current_dir;
use std::fs::{exists, File, OpenOptions};
use std::process::{Child, Stdio};
use std::{env, thread};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use colored::Colorize;
use hostname::get;
use os_pipe::{PipeReader, PipeWriter};
use rustyline::{Cmd, DefaultEditor, KeyCode, KeyEvent, Modifiers};
use rustyline::error::ReadlineError;
use crate::buildSteps::{buildCommand, parse};

pub fn shell (){
    let mut rl = DefaultEditor::new().unwrap();
    let user = env::var("USER").unwrap();
    let shellPgid = unsafe { libc::getpgrp() };
    unsafe {
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
    }
    if !exists(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap() {
        File::create(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap();
    }

    rl.bind_sequence(KeyEvent(KeyCode::Up, Modifiers::NONE), Cmd::PreviousHistory);
    rl.bind_sequence(KeyEvent(KeyCode::Down, Modifiers::NONE), Cmd::NextHistory);

    let historyPath = env::home_dir().unwrap().join(".conch_history");

    rl.load_history(&historyPath).unwrap();

    let term = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGHUP, signal_hook::consts::SIGTERM, signal_hook::consts::SIGQUIT] {
        signal_hook::flag::register(sig, Arc::clone(&term)).unwrap();
    }

    while !term.load(Ordering::Relaxed) {
        println!("{}{}{} {} ",
                 user.clone().purple().bold(),
                 "@".bold(),
                 get().unwrap().to_str().unwrap().red().bold(),
                 match env::current_dir().unwrap().file_name() {
                     Some(dir) => {
                         dir.to_str().unwrap().blue()
                     }
                     None => {
                         "/".blue()
                     }
                 }
        );

        let input = rl.readline("   > ");
        match input {
            Ok(mut input) => {
                input = input.trim().to_string();
                rl.add_history_entry(&input).unwrap();
                run(input);

                unsafe {
                    libc::tcsetpgrp(libc::STDIN_FILENO, shellPgid);
                }
            }
            Err(ReadlineError::Interrupted) => {
                continue
            }
            Err(ReadlineError::Eof) => {
                break
            }
            Err(_) => {
                print!("Error reading input");
            }
        }
    }
    rl.save_history(&historyPath).unwrap();
}

pub(crate) fn run (input: String) {

    let processes = parse(input);

    let mut run = true;

    let mut children = Vec::new();
    let mut group = 0;

    let mut pgid: Option<i32> = None;
    let mut prevStdout = None;

    for (command, args, mode, outputDirection) in processes.0.into_iter() {
        if run {
            let redirected;
            if command == "commandGroup".to_string() {
                let mut outCapture = false;
                if outputDirection == "pipe".to_string() {
                    outCapture = true;
                }

                let errCapture = false;
                let mut output = runGroup(processes.2[group].clone(), prevStdout, (outCapture, errCapture), &mut pgid);
                group += 1;

                prevStdout = Some(Stdio::from(output.0));
                children.append(&mut output.2);
            } else {
                let child;

                (child, redirected) = execute(command, args, mode, outputDirection.clone(), prevStdout, None, None, &mut pgid);
                match child {
                    Some(mut child) => {
                        if outputDirection == "pipe".to_string() && !redirected.0 {
                            prevStdout = Some(Stdio::from(child.stdout.take().unwrap()));
                        }
                        else {
                            prevStdout = None;
                        }
                        children.push(child);
                    }
                    None => {
                        prevStdout = None;
                    }
                }
            }
            match outputDirection.as_str() {
                "pipe" => {
                    run = true;
                },
                "then" => {

                    match children.last_mut() {
                        Some(child) => {
                            child.wait().unwrap();
                            children.pop();
                        }
                        None => {}
                    }

                    pgid = None;

                    run = true;
                },
                "or" => {

                    let exitCode;

                    match children.last_mut() {
                        Some(child) => {
                            exitCode = child.wait().unwrap();
                            children.pop();
                            if exitCode.success() {
                                run = false;
                            } else {
                                run = true;
                                pgid = None;
                            }
                        }
                        None => {
                            run = true;
                        }
                    }

                    children.pop();
                },
                "and" => {

                    let exitCode;

                    match children.last_mut() {
                        Some(child) => {
                            exitCode = child.wait().unwrap();
                            children.pop();
                            if exitCode.success() {
                                run = true;
                            } else {
                                run = false;
                                pgid = None;
                            }
                        }
                        None => {
                            run = false;
                        }
                    }

                    children.pop();
                },
                "background" => {

                    run = true;

                    let mut child = children.pop().unwrap();
                    children.pop();
                    thread::spawn(move || {
                        child.wait().unwrap();
                    });
                }
                _ => {
                    run = true;
                }
            }
        }
    }

    if let Some(pgid) = pgid {
        unsafe {
            libc::tcsetpgrp(libc::STDIN_FILENO, pgid);
        }
    }

    for mut child in children {
        child.wait().unwrap();
    }
}

fn runGroup (input: String, mut prevStdout: Option<Stdio>, capture: (bool, bool), pgid: &mut Option<i32>) -> (PipeReader, PipeReader, Vec<Child>) {
    let processes = parse(input);
    let mut children = Vec::new();

    let mut run = true;

    let (errReader, errWriter) = os_pipe::pipe().unwrap();
    let (outReader, outWriter) = os_pipe::pipe().unwrap();

    let mut out = None;
    let mut err = None;
    if capture.0 {
        out = Some(&outWriter);
    }
    if capture.1 {
        err = Some(&errWriter);
    }

    for (command, args, mode, outputDirection) in processes.0.into_iter() {
        if run {
            let (child, redirected) = execute(command, args, mode, outputDirection.clone(), prevStdout, out, err, pgid);
            match child {
                Some(mut child) => {
                    if outputDirection == "pipe".to_string() && !redirected.0 {
                        prevStdout = Some(Stdio::from(child.stdout.take().unwrap()));
                    } else {
                        prevStdout = None;
                    }
                    children.push(child);
                }
                None => {
                    prevStdout = None;
                }
            }
            match outputDirection.as_str() {
                "pipe" => {
                    run = true;
                },
                "then" => {

                    match children.last_mut() {
                        Some(child) => {
                            child.wait().unwrap();
                            children.pop();
                        }
                        None => {}
                    }

                    *pgid = None;

                    run = true;
                },
                "or" => {

                    let exitCode;

                    match children.last_mut() {
                        Some(child) => {
                            exitCode = child.wait().unwrap();
                            children.pop();
                            if exitCode.success() {
                                run = false;
                            } else {
                                run = true;
                                *pgid = None;
                            }
                        }
                        None => {
                            run = true;
                        }
                    }

                    children.pop();
                },
                "and" => {

                    let exitCode;

                    match children.last_mut() {
                        Some(child) => {
                            exitCode = child.wait().unwrap();
                            children.pop();
                            if exitCode.success() {
                                run = true;
                            } else {
                                run = false;
                                *pgid = None;
                            }
                        }
                        None => {
                            run = false;
                        }
                    }

                    children.pop();
                },
                "background" => {

                    run = true;

                    let mut child = children.pop().unwrap();
                    children.pop();
                    thread::spawn(move || {
                        child.wait().unwrap();
                    });
                }
                _ => {
                    run = true;
                }
            }
        }
    }

    (outReader, errReader, children)
}

fn execute (command: String, args: Vec<String>, mut mode: ([i32; 4], [String; 3]), outputDirection: String, prevStdout: Option<Stdio>, errOutput: Option<(&PipeWriter)>, outOutput: Option<(&PipeWriter)>, pgid: &mut Option<i32>) -> (Option<Child>, (bool, bool)) {
    let mut error = String::new();
    if !builtIns(command.clone(), args.clone(), &mut error) {
        let mut error = String::new();

        let mut errRedirected = false;
        let mut outRedirected = false;
        let mut stdin;

        match prevStdout {
            Some(stdout) => {
                stdin = Some(stdout);
            }
            None => {
                stdin = None;
            }
        }

        let mut stdout;
        let mut stderr;

        match errOutput {
            Some(output) => {
                stderr = Some(Stdio::from(output.try_clone().unwrap()));
            }
            None => {
                stderr = None;
            }
        }
        match outOutput {
            Some(output) => {
                stdout = Some(Stdio::from(output.try_clone().unwrap()));
            }
            None => {
                stdout = None;
            }
        }

        match mode.0[1] {
            1 => {
                match File::open(mode.1[1].clone()) {
                    Ok(file) => {
                        stdin = Option::from(Stdio::from(file));
                    },
                    Err(_) => {
                        eprintln!("Error opening file: {}", mode.1[1]);
                        return (None, (true, true));
                    }
                }
            }
            _ => {}
        }
        match mode.0[3] {
            1 => {
                mode.1[2] = mode.1[0].clone();
                mode.0[2] = mode.0[0].clone();
            },
            2 => {
                mode.1[0] = mode.1[2].clone();
                mode.0[0] = mode.0[2].clone();
            },
            _ => {}
        }
        match mode.0[2] {
            1 => {
                let file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                file.set_len(0).unwrap();
                stderr = Some(Stdio::from(file));
                errRedirected = true;
            }
            2 => {
                let file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                stderr = Some(Stdio::from(file));
                errRedirected = true;
            }
            _ => {}
        }
        match mode.0[0] {
            1 => {
                let file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                file.set_len(0).unwrap();
                stdout = Some(Stdio::from(file));
                outRedirected = true;
            }
            2 => {
                let file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                stdout = Some(Stdio::from(file));
                outRedirected = true;
            }
            _ => {}
        }

        let child = buildCommand(command, args, stdin, stdout, stderr, &mut error, outputDirection.clone(), *pgid);

        return match child {
            Some(child) => {
                if pgid.is_none() {
                    *pgid = Some(child.id() as i32);
                }
                (Some(child), (outRedirected, errRedirected))
            },
            None => {
                eprint!("{}", error);
                (None , (true, true))
            }
        }
    }
    (None, (true, true))
}

fn builtIns(command: String, args : Vec<String>, error: &mut String) -> bool{
    match command.as_str() {
        "cd" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            } else if args.len() == 0 {
                set_current_dir(env::home_dir().unwrap()).unwrap();
            } else {
                let mut newDir = env::current_dir().unwrap();
                newDir.push(args[0].clone());
                if newDir.exists() {
                    set_current_dir(newDir).unwrap();
                }
                else {
                    *error = "No such directory\n".to_string();
                }
            }
            true
        },
        "exit" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            } else if args.len() == 0 {
                std::process::exit(0);
            } else {
                match args[0].parse::<i32>() {
                    Ok(_) => {
                        std::process::exit(args[0].parse::<i32>().unwrap());
                    },
                    Err(_) => {
                        *error = "Invalid argument: ".to_string()+ args[0].as_str()+"\n";
                    }
                }
            }
            true
        },
        _ => {
            false
        }
    }
}