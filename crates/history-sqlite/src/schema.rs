diesel::table! {
    runs (id) {
        id -> Integer,
        started_at -> BigInt,
        commit_sha -> Text,
        event -> Text,
        succeeded -> Bool,
        cancelled -> Bool,
    }
}

diesel::table! {
    stages (id) {
        id -> Integer,
        run_id -> Integer,
        name -> Text,
        status -> Text,
        millis -> BigInt,
        log -> Text,
        offset_millis -> Nullable<BigInt>,
        depends_on -> Text,
    }
}
