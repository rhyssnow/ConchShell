#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

mod shell;
mod buildSteps;

use crate::shell::{subShell};

fn main (){
    subShell(String::new());
}