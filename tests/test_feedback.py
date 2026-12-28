import pytest

from agent_xuexitong._read.client import build_ics, expand_weeks, parse_courses
from agent_xuexitong.common import Problem
from agent_xuexitong.interaction import questions_of, validate_choices
from agent_xuexitong.reads import _schedule


def form(activity_type=14):
    row = {"id": "1", "type_id": activity_type, "title": "演示投票", "participated": False}
    question = {
        "id": "11",
        "type": 0,
        "ismust": 1,
        "content": "Question",
        "answer": [{"name": "A", "content": "a"}, {"name": "B", "content": "b"}],
    }
    rows = [question]
    if activity_type == 14:
        rows.extend([{**question, "type": 1, "id": "12"}, {"id": "13", "type": 4, "content": "Text"}])
    return questions_of(row, {"data": {"questionlist": rows}})


@pytest.mark.parametrize("bad", [{}, {"11": "Z"}, {"11": ["A", "B"]}, {"11": "A", "99": "A"}])
def test_poll_selection(bad):
    with pytest.raises(Problem):
        validate_choices(form(43), bad)


def test_questionnaire():
    answers = validate_choices(form(), {"11": "B", "12": ["A", "B"], "13": "Hello"})
    assert answers["11"] == ["B"] and answers["13"] == ["Hello"]
    with pytest.raises(Problem):
        validate_choices(form(), {"11": "B", "12": ["A", "A"]})


def test_timetable_and_calendar():
    raw = {
        "curriculum": {
            "currentWeek": 1,
            "firstWeekDate": 1704038400000,
            "lessonTimeConfigArray": ["08:15-09:00", "09:05-09:50"],
        },
        "lessons": [
            {
                "name": "读写课\nEND:VEVENT",
                "location": "A,2",
                "dayOfWeek": 1,
                "beginNumber": 1,
                "length": 2,
                "weeks": "1,3-4",
            }
        ],
    }
    lesson = _schedule(raw)["lessons"][0]
    assert (lesson["start"], lesson["end"], lesson["day"]) == ("08:15", "09:50", "2024-01-01")
    raw_data = build_ics(raw["lessons"], raw["curriculum"])
    assert raw_data.count("\r\nEND:VEVENT") == 3
    assert "\nEND:VEVENT\n" not in raw_data
    assert expand_weeks("1-500000000") == []


def test_course_dedup_keeps_same_name_different_classes():
    snippet = '<a href="/stucoursemiddle?courseid=123&clazzid={}&cpi=44"><span class="course-name" title="素描"></span></a>'
    rows = parse_courses(snippet.format(1) * 2 + snippet.format(2))
    assert len(rows) == 2 and rows[0]["name"] == rows[1]["name"] == "素描"
