<?php
$project = "RustPHP";
$description = "A small PHP-like interpreter written in Rust.";
echo '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>RustPHP</title></head><body>';
echo '<h1>' . $project . '</h1>';
echo '<p>' . $description . '</p>';
echo '<nav><a href="/">Home</a> | <a href="/about">About</a> | <a href="/features">Features</a> | <a href="/examples">Examples</a></nav>';
echo '<hr>';
echo '<h2>Hi!</h2>';
echo '<p>This is a small hobby project. The goal is to implement parts of PHP in Rust and learn how language runtimes work.</p>';
echo '<p>It is experimental, incomplete, and still being worked on.</p>';
echo '<h2>Try it</h2>';
echo '<pre><code>&lt;?php
echo "Hello, world!";
?&gt;</code></pre>';
echo '<p><a href="/examples">See a couple of examples</a>.</p>';
echo '<hr><p><small>RustPHP — made for learning and experimenting.</small></p>';
echo '</body></html>';