-- What GitHub says of a work's branch: when it said the branch was deleted (`gone`, from the
-- `delete` webhook or the schedule's look), which closes the work as a closed pull request
-- does, until a run of the branch opens it again; and when the schedule last saw it there
-- (`seen`), so it asks about each branch about once a day.
ALTER TABLE works ADD COLUMN gone REAL;
ALTER TABLE works ADD COLUMN seen REAL;
