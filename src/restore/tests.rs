    use super::*;
    use super::text::*;

    #[test]
    fn metadata_kind_logger_rows_duration_and_param_rows() {
        let log = "2026-11-13 10:00:00.123 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==>  Preparing: select * from user where id = ?\n\
                   2026-11-13 10:00:00.130 DEBUG 1 --- [main] c.e.mapper.UserMapper.selectById : ==> Parameters: 7(Long)\n\
                   <==      Total: 1\nTime: 12 ms";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select * from user where id = 7");
        assert_eq!(r.kind, "SELECT");
        assert_eq!(r.logger, "UserMapper.selectById");
        assert_eq!(r.rows, Some(1));
        assert_eq!(r.elapsed_ms, Some(12));
        assert_eq!(r.dialect, "mybatis");
        assert_eq!(r.param_rows.len(), 1);
        assert_eq!(r.param_rows[0].index, 1);
        assert_eq!(r.param_rows[0].raw, "7");
        assert_eq!(r.param_rows[0].java_type, "Long");
        assert_eq!(r.param_rows[0].rendered, "7");
    }

    #[test]
    fn hibernate_binding_parameters_are_restored() {
        let log = "Hibernate: select name from user where id = ? and status = ?\n\
                   binding parameter [1] as [BIGINT] - [7]\n\
                   binding parameter [2] as [VARCHAR] - [ACTIVE]";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "hibernate");
        assert_eq!(
            r.sql,
            "select name from user where id = 7 and status = 'ACTIVE'"
        );
        assert_eq!(r.param_rows.len(), 2);
    }

    #[test]
    fn p6spy_and_json_layout_lines_are_normalized() {
        let r = one(
            "|statement| select * from user where id = ?\n|parameters| 7(Long)",
            &plain(),
        );
        assert_eq!(r.dialect, "p6spy");
        assert_eq!(r.sql, "select * from user where id = 7");

        let json = "{\"message\":\"==>  Preparing: select 1 where id = ?\",\"level\":\"DEBUG\"}\n\
                    {\"message\":\"==> Parameters: 9(Long)\"}";
        let r2 = one(json, &plain());
        assert_eq!(r2.sql, "select 1 where id = 9");
    }

    #[test]
    fn risks_flag_unbounded_writes_and_select_all() {
        assert!(
            one(
                "Preparing: update user set status = 1\nParameters: ",
                &plain()
            )
            .risks
            .iter()
            .any(|x| x.contains("WHERE"))
        );
        assert!(
            one("Preparing: delete from user\nParameters: ", &plain())
                .risks
                .iter()
                .any(|x| x.contains("WHERE"))
        );
        assert!(
            one("Preparing: select * from user\nParameters: ", &plain())
                .risks
                .iter()
                .any(|x| x.contains("全表"))
        );
        assert!(
            one(
                "Preparing: select * from user where id = ?\nParameters: 1(Long)",
                &plain()
            )
            .risks
            .is_empty()
        );
    }

    #[test]
    fn duration_rows_and_kind_helpers() {
        assert_eq!(
            parse_duration_ms("2026-01-01 10:00:00 Time: 12 ms"),
            Some(12)
        );
        assert_eq!(parse_duration_ms("(123 ms)"), Some(123));
        assert_eq!(parse_duration_ms("no timing here"), None);
        assert_eq!(parse_rows("<==      Total: 42"), Some(42));
        assert_eq!(parse_rows("<==    Updates: 3"), Some(3));
        assert_eq!(parse_rows("nothing"), None);
        assert_eq!(sql_kind("  select 1"), "SELECT");
        assert_eq!(sql_kind("insert into t values (1)"), "INSERT");
        assert_eq!(sql_kind("update t set a=1 where id=1"), "UPDATE");
        assert_eq!(sql_kind("whatever"), "SQL");
        assert!(
            detect_risks("drop table user")
                .iter()
                .any(|r| r.contains("DROP"))
        );
    }

    /// 交付给用户手动验收用的综合样本，同时作为回归用例固定下来。
    #[test]
    fn manual_test_sample_bundle_parses() {
        let log = "2026-11-13 14:02:11.101 DEBUG 12345 --- [main] com.example.mapper.UserMapper.selectById : ==>  Preparing: select id, name, status from t_user where id = ? and status = ?\n\
                   2026-11-13 14:02:11.104 DEBUG 12345 --- [main] com.example.mapper.UserMapper.selectById : ==> Parameters: 1001(Long), ACTIVE(String)\n\
                   <==      Total: 1\n\
                   Time: 12 ms\n\
                   2026-11-13 14:02:12.220  INFO 12345 --- [main] com.example.mapper.OrderMapper.insert : ==>  Preparing: insert into t_order (user_id, amount, remark) values (?, ?, ?)\n\
                   2026-11-13 14:02:12.221  INFO 12345 --- [main] com.example.mapper.OrderMapper.insert : ==> Parameters: 1001(Long), 199.50(BigDecimal), 含,逗号(String)\n\
                   <==    Updates: 1\n\
                   Time: 8 ms\n\
                   2026-11-13 14:02:13.300  WARN 12345 --- [main] com.example.mapper.UserMapper.updateAll : ==>  Preparing: update t_user set status = ?\n\
                   2026-11-13 14:02:13.301  WARN 12345 --- [main] com.example.mapper.UserMapper.updateAll : ==> Parameters: DISABLED(String)\n\
                   <==    Updates: 3\n\
                   Time: 5 ms\n\
                   2026-11-13 14:02:14.400 DEBUG 12345 --- [main] com.example.mapper.LogMapper.deleteAll : ==>  Preparing: delete from t_log\n\
                   2026-11-13 14:02:14.401 DEBUG 12345 --- [main] com.example.mapper.LogMapper.deleteAll : ==> Parameters: \n\
                   Time: 2 ms\n\
                   2026-11-13 14:02:15.500 DEBUG 12345 --- [main] com.example.mapper.UserMapper.search : ==>  Preparing: select * from t_user\n\
                   2026-11-13 14:02:15.501 DEBUG 12345 --- [main] com.example.mapper.UserMapper.search : ==> Parameters: \n\
                   <==      Total: 42\n\
                   Time: 31 ms\n\
                   2026-11-13 14:02:16.600 DEBUG 12345 --- [main] com.example.mapper.UserMapper.quoteTest : ==>  Preparing: select * from t_user where name = ? and note = ? and created = ? and flag = ?\n\
                   2026-11-13 14:02:16.601 DEBUG 12345 --- [main] com.example.mapper.UserMapper.quoteTest : ==> Parameters: O'Brien(String), null, 2026-01-02 03:04:05.0(Timestamp), true(Boolean)\n\
                   <==      Total: 0\n\
                   Time: 7 ms";
        let (rs, notes) = restore(log, &plain());
        assert!(notes.is_empty(), "unexpected notes: {notes:?}");
        assert_eq!(rs.len(), 6);
        assert_eq!(rs[0].kind, "SELECT");
        assert_eq!(rs[0].logger, "UserMapper.selectById");
        assert_eq!(rs[0].rows, Some(1));
        assert_eq!(rs[0].elapsed_ms, Some(12));
        assert_eq!(rs[0].param_rows.len(), 2);
        assert_eq!(rs[1].kind, "INSERT");
        assert_eq!(rs[1].logger, "OrderMapper.insert");
        assert_eq!(rs[1].rows, Some(1));
        assert_eq!(rs[1].param_rows.len(), 3);
        assert!(rs[2].risks.iter().any(|x| x.contains("WHERE")));
        assert!(rs[3].risks.iter().any(|x| x.contains("WHERE")));
        assert!(rs[4].risks.iter().any(|x| x.contains("全表")));
        assert_eq!(rs[4].rows, Some(42));
        assert_eq!(rs[4].elapsed_ms, Some(31));
        assert!(rs[5].sql.contains("O''Brien"));
        assert!(rs[5].sql.contains("NULL"));
        assert_eq!(rs[5].param_rows.len(), 4);
    }

    fn plain() -> Options {
        Options {
            pretty: false,
            ..Options::default()
        }
    }

    fn one(log: &str, opt: &Options) -> Restored {
        let (mut r, notes) = restore(log, opt);
        assert!(notes.is_empty(), "unexpected notes: {notes:?}");
        assert_eq!(r.len(), 1, "expected exactly one SQL");
        r.pop().unwrap()
    }

    #[test]
    fn standard_mybatis_log() {
        let log = "==>  Preparing: select id, name from user where id = ? and name = ?\n\
                   ==> Parameters: 1(Long), 张三(String)\n\
                   <==      Total: 1";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "select id, name from user where id = 1 and name = '张三'"
        );
        assert_eq!(r.params, vec!["1", "'张三'"]);
        assert_eq!(r.types, vec!["Long", "String"]);
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn null_and_numeric_and_boolean() {
        let log = "Preparing: insert into t(a,b,c,d,e) values (?,?,?,?,?)\n\
                   Parameters: 1(Integer), 3.14(Double), null, true(Boolean), 0(Long)";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "insert into t(a,b,c,d,e) values (1,3.14,NULL,true,0)"
        );
    }

    #[test]
    fn dates_are_quoted_and_quotes_are_escaped() {
        let log = "==>  Preparing: select * from t where created = ? and name = ?\n\
                   ==> Parameters: 2026-01-02 03:04:05.0(Timestamp), O'Brien(String)";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "select * from t where created = '2026-01-02 03:04:05' and name = 'O''Brien'"
        );
    }

    #[test]
    fn double_quote_mode_and_lowercase_null() {
        let opt = Options {
            quote: "double".into(),
            null_literal: "null".into(),
            ..plain()
        };
        let log = "Preparing: select * from t where a = ? and b = ?\nParameters: hi(String), null";
        let r = one(log, &opt);
        assert_eq!(r.sql, "select * from t where a = \"hi\" and b = null");
    }

    #[test]
    fn value_containing_comma_is_not_split() {
        let log = "Preparing: select * from t where a = ? and b = ?\n\
                   Parameters: hello,world(String), 2(Long)";
        let r = one(log, &plain());
        assert_eq!(r.params, vec!["'hello,world'", "2"]);
        assert_eq!(r.sql, "select * from t where a = 'hello,world' and b = 2");
    }

    #[test]
    fn question_marks_inside_strings_and_comments_are_kept() {
        let log = "Preparing: select '?', /* ? */ a from t where b = ? -- ?\nParameters: 7(Long)";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select '?', /* ? */ a from t where b = 7 -- ?");
    }

    #[test]
    fn placeholder_and_param_count_mismatch_warns() {
        let log = "Preparing: select ?, ? from t\nParameters: 1(Long)";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select 1, ? from t");
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("占位符比参数多 1 个"));

        let log = "Preparing: select ? from t\nParameters: 1(Long), 2(Long)";
        let r = one(log, &plain());
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("参数比占位符多 1 个"));
    }

    #[test]
    fn missing_parameters_line_is_reported() {
        let log = "==>  Preparing: select * from t where id = ?";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select * from t where id = ?");
        assert!(r.warnings[0].contains("缺 Parameters"));
    }

    #[test]
    fn logback_prefix_and_batch() {
        let log = "2026-11-11 14:00:00.001 DEBUG 1 --- [nio-8080-exec-1] c.e.UserMapper.selectById : ==>  Preparing: select * from user where id = ?\n\
                   2026-11-11 14:00:00.002 DEBUG 1 --- [nio-8080-exec-1] c.e.UserMapper.selectById : ==> Parameters: 42(Long)\n\
                   <==      Total: 1\n\
                   ==>  Preparing: delete from user where id = ?\n\
                   ==> Parameters: 42(Long)\n\
                   <==    Updates: 1";
        let (r, notes) = restore(log, &plain());
        assert!(notes.is_empty());
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].sql, "select * from user where id = 42");
        assert_eq!(r[1].sql, "delete from user where id = 42");
    }

    #[test]
    fn statement_only_input_gets_formatted() {
        let log = "select a, b from t where a = 1 and b = 2 order by a desc";
        let (r, notes) = restore(log, &Options::default());
        assert_eq!(r.len(), 1);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("没有 Preparing 前缀"));
        assert!(r[0].pretty.contains('\n'));
    }

    #[test]
    fn unrecognized_input_returns_hint() {
        let (r, notes) = restore("hello world", &plain());
        assert!(r.is_empty());
        assert!(notes[0].contains("没有识别到"));
    }

    #[test]
    fn empty_input_returns_hint() {
        let (r, notes) = restore("", &plain());
        assert!(r.is_empty());
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn pretty_breaks_clauses_but_keeps_sql_executable() {
        let opt = Options::default();
        let log = "Preparing: select id, name from user where id = ? and status = ? order by id desc limit 10\n\
                   Parameters: 1(Long), ACTIVE(String)";
        let r = one(log, &opt);
        assert_eq!(
            r.sql,
            "select id, name from user where id = 1 and status = 'ACTIVE' order by id desc limit 10"
        );
        assert!(r.pretty.contains("\nfrom user"));
        assert!(r.pretty.contains("\nwhere id = 1"));
        assert!(r.pretty.contains("\n  and status"));
        assert!(r.pretty.contains("\norder by id desc"));
        // 美化不能破坏引号里的内容
        assert!(r.pretty.contains("'ACTIVE'"));
    }

    #[test]
    fn uppercase_does_not_touch_string_literals() {
        let opt = Options {
            uppercase_keywords: true,
            pretty: false,
            ..Options::default()
        };
        let log = "Preparing: select 'select and from' from t where a = ?\nParameters: x(String)";
        let r = one(log, &opt);
        assert_eq!(r.pretty, "SELECT 'select and from' FROM t WHERE a = 'x'");
    }

    #[test]
    fn semicolon_option_appends_once() {
        let opt = Options {
            semicolon: true,
            ..plain()
        };
        let log = "Preparing: select 1;\nParameters: ";
        let r = one(log, &opt);
        assert_eq!(r.sql, "select 1;");
        assert_eq!(r.pretty, "select 1;");
    }

    #[test]
    fn fully_qualified_type_and_empty_string() {
        let log = "Preparing: update t set a = ?, b = ? where id = ?\n\
                   Parameters: 7(java.lang.Long), (String), 9(java.lang.Long)";
        // 带包名的数值类型按数值原样；空串 (String) 渲染成 '' 而不是 NULL。
        let r = one(log, &plain());
        assert_eq!(r.sql, "update t set a = 7, b = '' where id = 9");
    }

    #[test]
    fn empty_string_param_and_bracketed_empty_list() {
        let log = "Preparing: select * from t where a = ?\nParameters: []";
        let r = one(log, &plain());
        assert!(r.params.is_empty());
        assert_eq!(r.sql, "select * from t where a = ?");
    }

    #[test]
    fn options_normalize_bad_values() {
        let o = Options {
            quote: "weird".into(),
            null_literal: "weird".into(),
            ..Options::default()
        }
        .normalize();
        assert_eq!(o.quote, "single");
        assert_eq!(o.null_literal, "NULL");
    }

    #[test]
    fn utf8_truncation_never_panics() {
        let mut big = String::from("==>  Preparing: select ?, ? from t\n==> Parameters: ");
        big.push_str(&"张三".repeat(MAX_INPUT_BYTES));
        let (r, notes) = restore(&big, &plain());
        assert!(!r.is_empty());
        assert!(notes.iter().any(|n| n.contains("512 KiB")));
    }

    #[test]
    fn batch_limit_is_enforced() {
        let mut log = String::new();
        for i in 0..MAX_ENTRIES + 5 {
            log.push_str(&format!("Preparing: select {i} from dual\nParameters: \n"));
        }
        let (r, notes) = restore(&log, &plain());
        assert_eq!(r.len(), MAX_ENTRIES);
        assert!(notes.iter().any(|n| n.contains("最多只处理前")));
    }

    #[test]
    fn cjk_and_double_quote_escaping() {
        let opt = Options {
            quote: "double".into(),
            ..plain()
        };
        let log = "Preparing: select * from t where a = ?\nParameters: say \"hi\"(String)";
        let r = one(log, &opt);
        assert_eq!(r.sql, "select * from t where a = \"say \"\"hi\"\"\"");
    }

    #[test]
    fn mybatis_prefix_variants_and_multi_placeholders() {
        // 标准 `- ==>`（中间有空格）与 `-==>`（p6spy 风格）都要能认
        let log = "2026-12-17 11:39:32.046 [jxc-master] [http-nio-99-exec-9:-1000000] DEBUG c.w.c.j.b.b.d.m.PlSenderMapper.selectByExample 159 - ==>  Preparing: select id, profile_id from pl_sender WHERE ( profile_id = ? and id in ( ? , ? , ? , ? ) )\n\
                   2026-12-17 11:39:32.047 [jxc-master] [http-nio-99-exec-9:-1000000] DEBUG c.w.c.j.b.b.d.m.PlSenderMapper.selectByExample 159 - ==> Parameters: 1000000(BigDecimal), 2000001(BigDecimal), 2000002(BigDecimal), 2000003(BigDecimal), 2000004(BigDecimal)";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "select id, profile_id from pl_sender WHERE ( profile_id = 1000000 and id in ( 2000001 , 2000002 , 2000003 , 2000004 ) )"
        );

        // `[MyBatis] Preparing:` / 无 ==>
        let r = one(
            "[MyBatis] Preparing: select * from t where id = ?\n[MyBatis] Parameters: 1(Long)",
            &plain(),
        );
        assert_eq!(r.sql, "select * from t where id = 1");

        // ANSI 颜色转义
        let esc = '\u{1b}';
        let ansi = format!(
            "{esc}[32m==>  Preparing:{esc}[0m select * from user where id = ?\n{esc}[36m==> Parameters:{esc}[0m 7(Long)"
        );
        let r = one(&ansi, &plain());
        assert_eq!(r.sql, "select * from user where id = 7");
        assert!(!r.sql.contains('\u{1b}'));
    }

    #[test]
    fn batch_parameters_produce_one_statement_per_set() {
        let log = "==>  Preparing: INSERT INTO log (a,b,c) VALUES (?, ?, ?)\n\
                   ==> Parameters: 1(Integer), 2(Integer), 3(Integer)\n\
                   ==> Parameters: 4(Integer), 5(Integer), 6(Integer)\n\
                   ==> Parameters: 7(Integer), 8(Integer), 9(Integer)";
        let (rs, notes) = restore(log, &plain());
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(rs.len(), 3);
        assert_eq!(rs[0].sql, "INSERT INTO log (a,b,c) VALUES (1, 2, 3)");
        assert_eq!(rs[1].sql, "INSERT INTO log (a,b,c) VALUES (4, 5, 6)");
        assert_eq!(rs[2].sql, "INSERT INTO log (a,b,c) VALUES (7, 8, 9)");
    }

    #[test]
    fn null_string_is_quoted_while_bare_null_is_null() {
        let log = "Preparing: select ? as a, ? as b, ? as c\n\
                   Parameters: null, null(String), null(Integer)";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select NULL as a, 'null' as b, NULL as c");
    }

    #[test]
    fn row_lines_do_not_override_total_count() {
        let log = "==>  Preparing: select id from t where id = ?\n\
                   ==> Parameters: 1(Long)\n\
                   <==    Columns: id\n\
                   <==        Row: 1\n\
                   <==      Total: 42";
        let r = one(log, &plain());
        assert_eq!(r.rows, Some(42), "Row 是数据行不是行数统计");
    }

    #[test]
    fn hibernate_logger_sql_and_bindings_are_restored() {
        let log = "2023-04-08T09:31:54.232+01:00 DEBUG 164224 --- [ main] org.hibernate.SQL : select name from user where id = ? and status = ?\n\
                   2023-04-08T09:31:54.232+01:00 TRACE 164224 --- [ main] org.hibernate.orm.jdbc.bind : binding parameter [1] as [BIGINT] - [7]\n\
                   2023-04-08T09:31:54.232+01:00 TRACE 164224 --- [ main] org.hibernate.orm.jdbc.bind : binding parameter [2] as [VARCHAR] - [ACTIVE]";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "hibernate");
        assert_eq!(
            r.sql,
            "select name from user where id = 7 and status = 'ACTIVE'"
        );
        assert_eq!(r.param_rows.len(), 2);
    }

    #[test]
    fn hibernate_6_3_parenthesised_bindings_keep_types() {
        let log = "2024-08-13T11:23:53.752-04:00 DEBUG 16456 --- [nio-8080-exec-9] org.hibernate.SQL : select * from users where id = ? and status = ? and created_at > ?\n\
                   2024-08-13T11:23:53.752-04:00 TRACE 16456 --- [nio-8080-exec-9] org.hibernate.orm.jdbc.bind : binding parameter (1:BIGINT) <- [7]\n\
                   2024-08-13T11:23:53.752-04:00 TRACE 16456 --- [nio-8080-exec-9] org.hibernate.orm.jdbc.bind : binding parameter (2:VARCHAR) <- [ACTIVE]\n\
                   2024-08-13T11:23:53.752-04:00 TRACE 16456 --- [nio-8080-exec-9] org.hibernate.orm.jdbc.bind : binding parameter (3:TIMESTAMP) <- [2026-11-23T10:15:30Z]";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "select * from users where id = 7 and status = 'ACTIVE' and created_at > '2026-11-23T10:15:30Z'"
        );

        // 类型是 VARCHAR 时，长得像数字的字符串也要加引号
        let log = "Hibernate: select * from t where code = ?\n\
                   binding parameter (1:VARCHAR) <- [123]";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select * from t where code = '123'");

        // 空串与 null
        let log = "Hibernate: select * from t where a = ? and b = ?\n\
                   binding parameter (1:VARCHAR) <- []\n\
                   binding parameter (2:VARCHAR) <- [null]";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select * from t where a = '' and b = NULL");
    }

    #[test]
    fn hibernate_formatted_multiline_sql_is_joined() {
        let log = "Hibernate: \n\
                   \x20   select\n\
                   \x20       user0_.id as id1_0_,\n\
                   \x20       user0_.name as name2_0_\n\
                   \x20   from\n\
                   \x20       user user0_\n\
                   \x20   where\n\
                   \x20       user0_.id=?\n\
                   \x20       and user0_.status=?\n\
                   binding parameter [1] as [BIGINT] - [7]\n\
                   binding parameter [2] as [VARCHAR] - [ACTIVE]";
        let r = one(log, &plain());
        assert!(
            r.sql.contains("from user user0_"),
            "格式化多行 SQL 应拼回一条：{}",
            r.sql
        );
        assert!(
            r.sql
                .contains("where user0_.id=7 and user0_.status='ACTIVE'"),
            "{}",
            r.sql
        );
    }

    #[test]
    fn hibernate_old_binding_style_is_restored() {
        let log = "Hibernate: insert into transaction (a,b) values (?, ?)\n\
                   13:33:07,253 DEBUG FloatType:133 - binding '10.0' to parameter: 1\n\
                   13:33:07,253 DEBUG FloatType:133 - binding '1.1' to parameter: 2";
        let r = one(log, &plain());
        assert_eq!(r.sql, "insert into transaction (a,b) values (10.0, 1.1)");
    }

    #[test]
    fn hibernate_unindexed_binding_and_no_binding_sql() {
        let log = "Hibernate: insert into t (a) values (?)\n\
                   binding parameter as [VARCHAR] - [Glasgow]";
        let r = one(log, &plain());
        assert_eq!(r.sql, "insert into t (a) values ('Glasgow')");
    }

    #[test]
    fn shardingsphere_actual_sql_with_params() {
        let log = "2026-10-29T20:23:44.108+08:00 INFO 15408 --- [nio-8080-exec-4] ShardingSphere-SQL : Logic SQL: SELECT id FROM t_order WHERE (user_id = ?) LIMIT ?,?\n\
                   2026-10-29T20:23:44.108+08:00 INFO 15408 --- [nio-8080-exec-4] ShardingSphere-SQL : Actual SQL: ds_0 ::: SELECT id FROM t_order_0 WHERE (user_id = ?) LIMIT ?,? ::: [1000, 10, 10]";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "sharding");
        assert_eq!(
            r.sql,
            "SELECT id FROM t_order_0 WHERE (user_id = 1000) LIMIT 10,10"
        );

        let log =
            "INFO ShardingSphere-SQL - Actual SQL: ds1 ::: select * from t_user_1 where id = 1";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select * from t_user_1 where id = 1");
    }

    #[test]
    fn p6spy_default_line_uses_effective_sql() {
        let log = "26:33 #1607390793732 | took 7ms | statement | connection 0| url jdbc:p6spy:mysql://localhost:3306/code_sample | select * from user where username = ? and password = ? | select * from user where username = 'admin' and password = '123456';";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "p6spy");
        assert_eq!(
            r.sql,
            "select * from user where username = 'admin' and password = '123456';"
        );
        assert_eq!(r.elapsed_ms, Some(7));

        let log = "1683396972301|0|statement|select next value for student_seq";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select next value for student_seq");
        assert_eq!(r.elapsed_ms, Some(0));
    }

    #[test]
    fn mybatis_plus_p6spy_and_custom_sql_lines() {
        let log = "2023-04-03 17:15:28.833 INFO [http-nio-8099-exec-2] --> : Consume Time:37 ms 2023-04-03 17:15:28\n\
                   Execute SQL:select * from test where id = 1";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "p6spy");
        assert_eq!(r.sql, "select * from test where id = 1");
        assert_eq!(r.elapsed_ms, Some(37));

        let log = "Consume Time:29 ms 2023-05-24 15:34:44 Execute SQL:SELECT * FROM sys_user WHERE user_id = 4";
        let r = one(log, &plain());
        assert_eq!(r.sql, "SELECT * FROM sys_user WHERE user_id = 4");
        assert_eq!(r.elapsed_ms, Some(29));

        // 自定义 p6spy 输出：连接信息 / SQL耗时 / sql：
        let log = "2026-12-17 16:00:10.440 INFO  49752 INSURANCE-FILEHANDING [N/A] [scheduling-1] p6spy -\n\
                   连接信息：statement-598\n\
                   SQL耗时：0 ms\n\
                   sql：select * from t_archive_relation_task where consumetype = '1' order by createdon asc limit 100";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "p6spy");
        assert_eq!(r.elapsed_ms, Some(0));
        assert_eq!(
            r.sql,
            "select * from t_archive_relation_task where consumetype = '1' order by createdon asc limit 100"
        );
    }

    #[test]
    fn log4jdbc_sqltiming_extracts_sql_and_duration() {
        let log = "13:25:31.736 [1659326468@qtp-1849186564-196] INFO jdbc.sqltiming - select * from user where id = 1 {executed in 5 msec}";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "log4jdbc");
        assert_eq!(r.sql, "select * from user where id = 1");
        assert_eq!(r.elapsed_ms, Some(5));

        let both = "INFO jdbc.sqlonly - select * from user where id = 1\n\
                    INFO jdbc.sqltiming - select * from user where id = 1 {executed in 5 msec}";
        let r = one(both, &plain());
        assert_eq!(r.sql, "select * from user where id = 1");
        assert_eq!(
            r.elapsed_ms,
            Some(5),
            "sqlonly 与 sqltiming 同一条应合并并保留耗时"
        );
    }

    #[test]
    fn jooq_bind_values_line_is_preferred() {
        let log = "DEBUG org.jooq.tools.LoggerListener - Executing query : select \"BOOK\".\"ID\" from \"BOOK\" where \"BOOK\".\"ID\" = ? limit ? offset ?\n\
                   DEBUG org.jooq.tools.LoggerListener - -> with bind values : select \"BOOK\".\"ID\" from \"BOOK\" where \"BOOK\".\"ID\" = 2 limit 2 offset 1\n\
                   DEBUG org.jooq.tools.LoggerListener - Fetched result : | ID|";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "jooq");
        assert_eq!(
            r.sql,
            "select \"BOOK\".\"ID\" from \"BOOK\" where \"BOOK\".\"ID\" = 2 limit 2 offset 1"
        );
    }

    #[test]
    fn eclipselink_bind_list_and_plain_sql() {
        let log = "2018-09-21 12:48:18.586 DEBUG [http-nio-8080-exec-5] eclipselink.sql - SELECT t1.ID FROM USER t1 WHERE (t1.ID = ? AND STATUS = ?) bind => [42, ACTIVE]";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "eclipselink");
        assert_eq!(
            r.sql,
            "SELECT t1.ID FROM USER t1 WHERE (t1.ID = 42 AND STATUS = 'ACTIVE')"
        );

        let log = "2016-02-28T08:56:25.445+0300|Fine: select nextval('SEQ_GEN_SEQUENCE')";
        // 没有 eclipselink logger 的裸 SQL 走 looks_like_sql 兜底即可；这里显式测带 logger 的
        let log2 =
            "2018-09-21 12:48:18.586 DEBUG [http] eclipselink.sql - SELECT * FROM T WHERE ID = 1";
        let r = one(log2, &plain());
        assert_eq!(r.sql, "SELECT * FROM T WHERE ID = 1");
        let _ = log;
    }

    #[test]
    fn spring_jdbctemplate_sql_and_parameter_lines() {
        let log = "2018-10-10 15:52:16.458 DEBUG 45116 --- [e-nio-81-exec-5] o.s.j.c.JdbcTemplate : Executing prepared SQL statement [select * from t_user where username = ? and state = ?]\n\
                   2018-10-10 15:52:16.459 TRACE 45116 --- [e-nio-81-exec-5] o.s.j.c.StatementCreatorUtils : Setting SQL statement parameter value: column index 1, parameter value [admin], value class [java.lang.String], SQL type unknown\n\
                   2018-10-10 15:52:16.459 TRACE 45116 --- [e-nio-81-exec-5] o.s.j.c.StatementCreatorUtils : Setting SQL statement parameter value: column index 2, parameter value [1], value class [java.lang.Integer], SQL type unknown";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "spring-jdbc");
        assert_eq!(
            r.sql,
            "select * from t_user where username = 'admin' and state = 1"
        );
        assert_eq!(r.param_rows.len(), 2);
    }

    #[test]
    fn eclipselink_el_style_logs_are_restored() {
        let log = "[EL Fine]: sql: 2012-07-04 22:26:20.98--ServerSession(1528617164)--Connection(2062869828)--Thread(Thread[tomcat-http--9,5,main])--SELECT schoolID, NAME FROM SCHOOL WHERE (schoolID = ?) bind => [42]";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "eclipselink");
        assert_eq!(
            r.sql,
            "SELECT schoolID, NAME FROM SCHOOL WHERE (schoolID = 42)"
        );

        let log = "[EL Fine]: sql: 2012-07-04 22:26:20.98--ServerSession(1)--Connection(2)--Thread(Thread[main,5,main])--select nextval('SEQ_GEN_SEQUENCE')";
        let r = one(log, &plain());
        assert_eq!(r.sql, "select nextval('SEQ_GEN_SEQUENCE')");
    }

    #[test]
    fn custom_p6spy_single_line_with_chinese_labels() {
        let log = "2023-10-01 12:00:00 | SQL耗时: 5ms | 语句: SELECT * FROM user WHERE name='John'";
        let r = one(log, &plain());
        assert_eq!(r.dialect, "p6spy");
        assert_eq!(r.elapsed_ms, Some(5));
        assert_eq!(r.sql, "SELECT * FROM user WHERE name='John'");
    }

    #[test]
    fn params_with_json_and_parentheses_keep_their_shape() {
        let log = "Preparing: insert into t (a,b,c) values (?,?,?)\n\
                   Parameters: {\"name\":\"地物\",\"value\":\"CBD\"}(String), hello(world)(String), 2(Long)";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "insert into t (a,b,c) values ('{\"name\":\"地物\",\"value\":\"CBD\"}','hello(world)',2)"
        );
    }

    #[test]
    fn java_timestamp_trailing_dot_zero_is_trimmed() {
        let log = "Preparing: select * from t where create_time = ?\n\
                   Parameters: 2026-11-20 10:00:00.0(Timestamp)";
        let r = one(log, &plain());
        assert_eq!(
            r.sql,
            "select * from t where create_time = '2026-11-20 10:00:00'"
        );
    }

    #[test]
    fn json_layout_with_escaped_ansi() {
        let esc = '\u{1b}';
        let msg = format!("{esc}[32m==>  Preparing:{esc}[0m select * from t where name = ?");
        let json = format!(
            "{}\n{}",
            serde_json::json!({"message": msg, "level": "DEBUG"}),
            serde_json::json!({"message": "==> Parameters: 张三(String)"})
        );
        let r = one(&json, &plain());
        assert_eq!(r.sql, "select * from t where name = '张三'");
    }