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

    for (command, args, mode, outputDirection) in processes.0.into_iter() {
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

                let mut stdout = outWriter;
                let mut stderr = errWriter;

                match mode.0[3] {
                    1 => {
                        stderr = stdout.try_clone().unwrap();
                    }
                    2 => {
                        stdout = stderr.try_clone().unwrap();
                    }
                    _ => {}
                }

                if mode.0[2] != 0 || (mode.0[3] == 1 && mode.0[0] != 0) {
                    errCapture = true;
                }
                if mode.0[0] != 0 || (mode.0[3] == 2 && mode.0[2] != 0){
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

                        runShell(processes.1[subShell].clone(), prevStdout, (outCapture, errCapture), (stdout, stderr));

                        std::process::exit(0);
                    } else {
                        drop(stderr);
                        drop(stdout);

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

                if mode.0[2] != 0 || (mode.0[3] == 1 && mode.0[0] != 0) {
                    errCapture = true;
                }
                if mode.0[0] != 0 || (mode.0[3] == 2 && mode.0[2] != 0){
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

                let mut output = runGroup(processes.2[group].clone(), prevStdout, (outCapture, errCapture), &mut pgid, mode.0[3]);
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
                prevStdout = processChild(child, &mut children, redirected, outputDirection.clone());

            }
            run = processOutputDirection(outputDirection, &mut children, &mut pgid);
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
            prevStdout = processChild(child, &mut children, redirected, outputDirection.clone());
            run = processOutputDirection(outputDirection, &mut children, &mut pgid);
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

fn runGroup (input: String, mut prevStdout: Option<Stdio>, capture: (bool, bool), pgid: &mut Option<i32>, merge: i32) -> (PipeReader, PipeReader, Vec<Child>) {
    let processes = parse(input);
    let mut children = Vec::new();

    let mut run = true;

    let (errReader, errWriter) = os_pipe::pipe().unwrap();
    let (outReader, outWriter) = os_pipe::pipe().unwrap();

    let mut out = None;
    let mut err = None;
    if capture.0 {
        if merge != 2 {
            out = Some(&outWriter);
        }
        else {
            out = Some(&errWriter);
        }
    }
    if capture.1 {
        if merge != 1 {
            err = Some(&errWriter);
        }
        else {
            err = Some(&outWriter);
        }
    }

    for (command, args, mode, outputDirection) in processes.0.into_iter() {
        if run {
            let (child, redirected) = execute(command, args, mode, outputDirection.clone(), prevStdout, out, err, pgid);
            prevStdout = processChild(child, &mut children, redirected, outputDirection.clone());
            run = processOutputDirection(outputDirection, &mut children, pgid);
        }
    }

    (outReader, errReader, children)
}

fn execute (command: String, args: Vec<String>, mode: ([i32; 4], [String; 3]), outputDirection: String, prevStdout: Option<Stdio>, outOutput: Option<&PipeWriter>, errOutput: Option<&PipeWriter>, pgid: &mut Option<i32>) -> (Option<Child>, (bool, bool)) {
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
                stderr = Some(output.try_clone().unwrap());
            }
            None => {
                stderr = None;
            }
        }
        match outOutput {
            Some(output) => {
                stdout = Some(output.try_clone().unwrap());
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

        let mut errFile: Option<File> = None;
        let mut outFile: Option<File> = None;

        let mut errReader = None;
        let mut outReader = None;

        match mode.0[2] {
            1 => {
                errFile = Some(OpenOptions::new().write(true).create(true).open(mode.1[2].clone()).unwrap());
                let (reader, writer) = os_pipe::pipe().unwrap();
                stderr = Some(writer);
                errReader = Some(reader);
                errRedirected = true;
            }
            2 => {
                errFile = Some(OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap());
                let (reader, writer) = os_pipe::pipe().unwrap();
                stderr = Some(writer);
                errReader = Some(reader);
                errRedirected = true;
            }
            _ => {}
        }
        match mode.0[0] {
            1 => {
                outFile = Some(OpenOptions::new().write(true).create(true).open(mode.1[0].clone()).unwrap());
                let (reader, writer) = os_pipe::pipe().unwrap();
                stdout = Some(writer);
                outReader = Some(reader);
                outRedirected = true;
            }
            2 => {
                outFile = Some(OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap());
                let (reader, writer) = os_pipe::pipe().unwrap();
                stdout = Some(writer);
                outReader = Some(reader);
                outRedirected = true;
            }
            _ => {}
        }

        let child = buildCommand(command, args, stdin, stdout, stderr, &mut error, outputDirection.clone(), *pgid, mode.0[3]);

        match outFile {
            Some(mut file) => {
                if outReader.is_some() {
                    copy(&mut outReader.unwrap(), &mut file).unwrap();
                }
            }
            None => {}
        }

        match errFile {
            Some(mut file) => {
                if errReader.is_some() {
                    copy(&mut errReader.unwrap(), &mut file).unwrap();
                }
            }
            None => {}
        }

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
                remove_var(args.iter().nth(0).unwrap()).unwrap();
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

fn processChild (child: Option<Child>, children: &mut Vec<Child>, redirected: (bool, bool), outputDirection: String) -> Option<Stdio> {
    let prevStdout;
    match child {
        Some(mut child) => {
            match outputDirection.as_str() {
                "pipe" => {
                    if !redirected.0 {
                        prevStdout = Some(Stdio::from(child.stdout.take().unwrap()));
                    }
                    else {
                        prevStdout =  None;
                    }
                }
                "errPipe" => {
                    if !redirected.1 {
                        prevStdout =  Some(Stdio::from(child.stderr.take().unwrap()));
                    }
                    else {
                        prevStdout =  None;
                    }
                }
                "doublePipe" => {
                    let (reader, writer) = os_pipe::pipe().unwrap();
                    if !redirected.0 {
                        let mut childStdout = child.stdout.take().unwrap();
                        copy(&mut childStdout, &mut writer.try_clone().unwrap()).unwrap();
                    }
                    if !redirected.1 {
                        let mut childStderr = child.stderr.take().unwrap();
                        copy(&mut childStderr, &mut writer.try_clone().unwrap()).unwrap();
                    }

                    prevStdout = Some(Stdio::from(reader));
                }
                _ => {
                    prevStdout = None;
                }
            }
            children.push(child);
        }
        None => {
            prevStdout = None;
        }

    }
    prevStdout
}

fn processOutputDirection (outputDirection: String, children: &mut Vec<Child>, pgid: &mut Option<i32>) -> bool {
    let run;
    match outputDirection.as_str() {
        "pipe" | "errPipe" | "doublePipe" => {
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
    run
}