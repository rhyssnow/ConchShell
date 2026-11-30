use std::env::set_current_dir;
use std::fs::{ File, OpenOptions};
use std::process::{Child, Stdio};
use std::{env, thread};
use std::io::{copy};
use globenv::*;
use os_pipe::{PipeReader, PipeWriter};
use crate::buildSteps::{buildCommand, parse};

pub(crate) fn run (input: String) {

    let processes = parse(input);

    let mut run = true;

    let mut children = Vec::new();

    let mut group = 0;
    let mut subShell = 0;

    let mut pgid: Option<i32> = None;
    let mut prevStdout = None;
    let mut subShellPids = Vec::new();

    for (command, args, mut mode, outputDirection) in processes.0.into_iter() {
        if run {
            let redirected;
            if command == "subShell" {
                let mut outCapture = false;
                if outputDirection == "pipe".to_string() {
                    outCapture = true;
                }

                let mut errCapture = false;

                let (mut errReader, errWriter) = os_pipe::pipe().unwrap();
                let (mut outReader, outWriter) = os_pipe::pipe().unwrap();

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
                if mode.0[2] != 0{
                    errCapture = true;
                }
                if mode.0[0] != 0{
                    outCapture = true;
                }
                match mode.0[1] {
                    1 => {
                        match File::open(mode.1[1].clone()) {
                            Ok(file) => {
                                prevStdout = Option::from(Stdio::from(file));
                            },
                            Err(_) => {
                                eprintln!("Error opening file: {}", mode.1[1]);
                                continue;
                            }
                        }
                    }
                    _ => {}
                }

                unsafe {
                    let pid = libc::fork();

                    if pid == -1 {
                        eprintln!("Error: fork() failed");
                    } else if pid == 0 {
                        drop(errReader);
                        drop(outReader);

                        runShell(processes.1[subShell].clone(), prevStdout, (outCapture, errCapture), (outWriter, errWriter));

                        std::process::exit(0);
                    } else {
                        drop(errWriter);
                        drop(outWriter);

                        if outputDirection == "pipe".to_string() {
                            prevStdout = Some(Stdio::from(outReader.try_clone().unwrap()));
                        }

                        subShellPids.push(pid);
                    }
                }
                match mode.0[2] {
                    1 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                        file.set_len(0).unwrap();
                        copy (& mut errReader, &mut file).unwrap();
                        prevStdout = None;
                    }
                    2 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                        copy (& mut errReader, &mut file).unwrap();
                        prevStdout = None;
                    }
                    _ => {}
                }
                match mode.0[0] {
                    1 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                        file.set_len(0).unwrap();
                        copy (& mut outReader, &mut file).unwrap();
                        prevStdout = None;
                    }
                    2 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                        copy (& mut outReader, &mut file).unwrap();
                        prevStdout = None;
                    }
                    _ => {}
                }
                subShell += 1;
            } else if command == "commandGroup".to_string() {
                let mut outCapture = false;
                if outputDirection == "pipe".to_string() {
                    outCapture = true;
                }

                let mut errCapture = false;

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
                if mode.0[2] != 0{
                    errCapture = true;
                }
                if mode.0[0] != 0{
                    outCapture = true;
                }
                match mode.0[1] {
                    1 => {
                        match File::open(mode.1[1].clone()) {
                            Ok(file) => {
                                prevStdout = Option::from(Stdio::from(file));
                            },
                            Err(_) => {
                                eprintln!("Error opening file: {}", mode.1[1]);
                                continue;
                            }
                        }
                    }
                    _ => {}
                }

                let mut output = runGroup(processes.2[group].clone(), prevStdout, (outCapture, errCapture), &mut pgid);
                group += 1;

                prevStdout = Some(Stdio::from(output.0.try_clone().unwrap()));

                match mode.0[2] {
                    1 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                        file.set_len(0).unwrap();
                        copy (& mut output.1, &mut file).unwrap();
                        prevStdout = None;
                    }
                    2 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                        copy (& mut output.1, &mut file).unwrap();
                        prevStdout = None;
                    }
                    _ => {}
                }
                match mode.0[0] {
                    1 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                        file.set_len(0).unwrap();
                        copy (& mut output.0, &mut file).unwrap();
                        prevStdout = None;
                    }
                    2 => {
                        let mut file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                        copy (& mut output.0, &mut file).unwrap();
                        prevStdout = None;
                    }
                    _ => {}
                }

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
    for pid in subShellPids {
        unsafe {
            let mut status: libc::c_int = 0;
            libc::waitpid(pid, &mut status, 0);
        }
    }
}
fn runShell (input: String, mut prevStdout: Option<Stdio>, capture: (bool, bool), pipes: (PipeWriter, PipeWriter)) {
    let processes = parse(input);
    let mut children = Vec::new();

    let mut run = true;

    let mut out = None;
    let mut err = None;

    let mut pgid: Option<i32> = None;

    if capture.0 {
        out = Some(&pipes.0);
    }
    if capture.1 {
        err = Some(&pipes.1);
    }

    for (command, args, mode, outputDirection) in processes.0.into_iter() {
        if run {
            let (child, redirected) = execute(command, args, mode, outputDirection.clone(), prevStdout, out, err, &mut pgid);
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

fn execute (command: String, args: Vec<String>, mut mode: ([i32; 4], [String; 3]), outputDirection: String, prevStdout: Option<Stdio>, outOutput: Option<&PipeWriter>, errOutput: Option<&PipeWriter>, pgid: &mut Option<i32>) -> (Option<Child>, (bool, bool)) {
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
        "export" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            }  else if args.len() == 1 {
                match args[0].parse::<String>() {
                    Ok(argument) => {
                        if argument.contains('=') {
                            let mut key = String::new();
                            let mut value = String::new();
                            let mut keyDone = false;

                            for char in argument.chars() {
                                if char == '=' {
                                    keyDone = true;
                                } else if !keyDone {
                                    key.push(char);
                                } else {
                                    value.push(char);
                                }
                            }

                            set_var(key.as_str(), value.as_str()).unwrap();
                        } else {
                            *error = "Invalid argument: ".to_string()+ args[0].as_str()+"\n";
                        }
                    },
                    Err(_) => {
                        *error = "Invalid argument: ".to_string()+ args[0].as_str()+"\n";
                    }
                }
            }
            true
        },
        "unset" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            } else if args.len() == 1 {
                unsafe {
                    remove_var(args.iter().nth(0).unwrap()).unwrap();
                }
            }
            true
        }
        _ => {
            if command.contains('=') {
                let mut key = String::new();
                let mut value = String::new();
                let mut keyDone = false;

                for char in command.chars() {
                    if char == '=' {
                        keyDone = true;
                    } else if !keyDone {
                        key.push(char);
                    } else {
                        value.push(char);
                    }
                }

                unsafe {
                    env::set_var(key.as_str(), value.as_str());
                }
                return true;
            }
            false
        }
    }
}