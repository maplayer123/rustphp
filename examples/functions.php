<?php
function greet($name) {
    return "Hello, " . $name . "!";
}

function add($a, $b) {
    return $a + $b;
}

echo greet("RustPHP"), PHP_EOL;
echo "2 + 40 = ", add(2, 40), PHP_EOL;