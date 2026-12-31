#!/usr/bin/env node
// node build.mjs --platform <platform> --out <dir>: compiles the server for one platform into <dir>/bin/.
import { build } from '../../kit/build.mjs'

build('local_subsidy_settlement')
